use crate::messenger::dispatch::{DraftContext, request_approval, revise_reply};
use hmac::{Hmac, Mac};
use rand::{RngCore, rngs::OsRng};
use reqwest::{Client, Url};
use sha2::{Digest, Sha256};
use sqlx::{MySqlPool, Row};
use std::time::Duration;

/// message_ref holds a random public nonce. The stable link secret requires the worker key.
pub struct LinkKey([u8; 32]);

impl LinkKey {
    pub fn from_hex(value: &str) -> Result<Self, hex::FromHexError> {
        let mut key = [0; 32];
        hex::decode_to_slice(value, &mut key)?;
        Ok(Self(key))
    }
    fn derive(&self, reference: &str) -> [u8; 32] {
        let mut mac = Hmac::<Sha256>::new_from_slice(&self.0).expect("32-byte HMAC key");
        mac.update(reference.as_bytes());
        mac.finalize().into_bytes().into()
    }
    fn issue(&self) -> sqlx::Result<(String, [u8; 32])> {
        let mut nonce = [0; 32];
        OsRng
            .try_fill_bytes(&mut nonce)
            .map_err(|_| sqlx::Error::Protocol("Approval nonce unavailable".into()))?;
        let reference = format!("zalo:v1:{}", hex::encode(nonce));
        let token = self.derive(&reference);
        Ok((reference, token))
    }
    pub async fn request(
        &self,
        db: &MySqlPool,
        draft: &DraftContext,
        text: &str,
    ) -> sqlx::Result<Option<u64>> {
        let (reference, token) = self.issue()?;
        request_approval(db, draft, text, &token, &reference).await
    }
    pub async fn revise(
        &self,
        db: &MySqlPool,
        prior: u64,
        text: &str,
    ) -> sqlx::Result<Option<u64>> {
        let (reference, token) = self.issue()?;
        revise_reply(db, prior, text, &token, &reference).await
    }
}

pub struct ZaloNotifier {
    key: LinkKey,
    client: Client,
    endpoint: Url,
    public_origin: Url,
}
fn loopback(url: &Url) -> bool {
    matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"))
}

impl ZaloNotifier {
    pub fn approval_key(&self) -> &LinkKey {
        &self.key
    }
    pub fn from_env() -> Result<Self, Box<dyn std::error::Error>> {
        let key = LinkKey::from_hex(&std::env::var("AUTOMARKETING_APPROVAL_KEY")?)?;
        let public_origin = Url::parse(&std::env::var("AUTOMARKETING_PUBLIC_ORIGIN")?)?;
        if !(public_origin.scheme() == "https"
            || public_origin.scheme() == "http" && loopback(&public_origin))
            || public_origin.host().is_none()
            || !public_origin.username().is_empty()
            || public_origin.password().is_some()
            || public_origin.path() != "/"
            || public_origin.query().is_some()
            || public_origin.fragment().is_some()
        {
            return Err("Expected public HTTPS origin or local HTTP origin".into());
        }
        let endpoint = match std::env::var("AUTOMARKETING_ZALO_MOCK_ORIGIN") {
            Ok(value) => {
                let base = Url::parse(&value)?;
                if base.scheme() != "http" || !loopback(&base) {
                    return Err("Mock receiver must be local HTTP".into());
                }
                base.join("/botfixture/sendMessage")?
            }
            Err(std::env::VarError::NotPresent) => {
                let bot = std::env::var("AUTOMARKETING_ZALO_BOT_TOKEN")?;
                if bot.is_empty()
                    || !bot
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b":_-.".contains(&b))
                {
                    return Err("Invalid bot token".into());
                }
                Url::parse(&format!(
                    "https://bot-api.zaloplatforms.com/bot{bot}/sendMessage"
                ))?
            }
            Err(e) => return Err(e.into()),
        };
        let client = Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(10))
            .build()?;
        Ok(Self {
            key,
            client,
            endpoint,
            public_origin,
        })
    }

    /// Claim under lock, release before HTTP, fence late responses with the attempt number.
    pub async fn notify_one(&self, db: &MySqlPool) -> sqlx::Result<bool> {
        let mut tx = db.begin().await?;
        let row=sqlx::query("SELECT o.id,o.message_ref,o.attempts,a.id AS approval,a.token_hash,s.run_id,u.zalo_chat_ref,
            DATE_FORMAT(a.expires_at,'%Y-%m-%d %H:%i UTC') AS deadline,
            CAST(LEFT(a.content_snapshot->>'$.text',500) AS CHAR CHARACTER SET utf8mb4) AS excerpt
            FROM notification_outbox o JOIN approvals a ON a.id=o.approval_id
            JOIN run_steps s ON s.id=a.step_id AND s.revision=a.revision AND s.status='waiting' AND s.action='messenger_reply' AND s.payload=a.content_snapshot
            JOIN runs r ON r.id=s.run_id AND r.status='waiting_approval'
            JOIN workflows w ON w.id=r.workflow_id AND w.approver_id=a.approver_id
            JOIN pages p ON p.id=w.page_id AND p.meta_page_id=a.content_snapshot->>'$.draft.page'
            JOIN users u ON u.id=a.approver_id
            LEFT JOIN resource_grants g ON g.page_id=p.id AND g.grantee_id=u.id AND g.permission='approve'
            WHERE (p.owner_id=u.id OR g.id IS NOT NULL) AND a.status='pending' AND a.expires_at>UTC_TIMESTAMP(6)
              AND o.message_ref LIKE 'zalo:v1:%' AND ((o.status IN ('pending','failed') AND o.next_attempt_at<=UTC_TIMESTAMP(6))
              OR (o.status='sending' AND o.claim_until<=UTC_TIMESTAMP(6)))
            ORDER BY o.next_attempt_at,o.id LIMIT 1 FOR UPDATE SKIP LOCKED")
            .fetch_optional(tx.as_mut()).await?;
        let Some(row) = row else { return Ok(false) };
        let id: u64 = row.try_get("id")?;
        let attempt: u32 = row.try_get("attempts")?;
        sqlx::query("UPDATE notification_outbox SET status='sending',attempts=attempts+1,claim_until=UTC_TIMESTAMP(6)+INTERVAL 30 SECOND WHERE id=?")
            .bind(id).execute(tx.as_mut()).await?;
        tx.commit().await?;
        let secret = self.key.derive(row.try_get("message_ref")?);
        let hash: Vec<u8> = row.try_get("token_hash")?;
        let chat: Option<String> = row.try_get("zalo_chat_ref")?;
        let result = if Sha256::digest(secret).as_slice() != hash {
            Err("Approval link key mismatch")
        } else if let Some(chat) = chat.filter(|s| !s.is_empty()) {
            let approval: u64 = row.try_get("approval")?;
            let run: u64 = row.try_get("run_id")?;
            let deadline: String = row.try_get("deadline")?;
            let excerpt: String = row.try_get("excerpt")?;
            let mut link = self.public_origin.clone();
            link.set_path(&format!("/approvals/{approval}"));
            link.set_fragment(Some(&format!("token={}", hex::encode(secret))));
            let text = format!(
                "Duyệt trả lời Messenger · Run #{run}\n{excerpt}\nHạn duyệt: {deadline}\n{link}"
            );
            self.send(&chat, &text).await
        } else {
            Err("Approver has no linked Zalo chat")
        };
        let (status, receipt, error) = match result {
            Ok(mid) => ("sent", Some(mid), None),
            Err(reason) => ("failed", None, Some(reason)),
        };
        sqlx::query("UPDATE notification_outbox SET status=?,remote_id=?,last_error=?,claim_until=NULL,
            next_attempt_at=UTC_TIMESTAMP(6)+INTERVAL 30 SECOND WHERE id=? AND status='sending' AND attempts=?")
            .bind(status).bind(receipt).bind(error).bind(id).bind(u64::from(attempt)+1).execute(db).await?;
        Ok(true)
    }
    async fn send(&self, chat: &str, text: &str) -> Result<String, &'static str> {
        let res = self
            .client
            .post(self.endpoint.clone())
            .json(&serde_json::json!({"chat_id":chat,"text":text}))
            .send()
            .await
            .map_err(|_| "Zalo request failed")?;
        if !res.status().is_success() {
            return Err("Zalo HTTP error");
        }
        let body: serde_json::Value = res.json().await.map_err(|_| "Invalid Zalo response")?;
        if body["ok"] != true {
            return Err("Zalo rejected notification");
        }
        body["result"]["message_id"]
            .as_str()
            .filter(|s| !s.is_empty() && s.len() <= 255)
            .map(str::to_owned)
            .ok_or("Missing Zalo receipt")
    }
}
