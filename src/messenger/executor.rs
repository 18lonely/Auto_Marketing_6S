//! Local Messenger receiver used to exercise the complete worker path.
use super::dispatch::{self, Dispatch, DraftContext, Outgoing};
use crate::zalo::LinkKey;
use serde_json::{Value, json};
use sqlx::{MySql, MySqlPool, Row, Transaction};
use std::{net::SocketAddr, time::Duration};

pub struct Executor {
    client: reqwest::Client,
    endpoint: String,
}

impl Executor {
    pub fn from_env() -> Result<Option<Self>, Box<dyn std::error::Error>> {
        let address = match std::env::var("AUTOMARKETING_MESSENGER_MOCK_ADDR") {
            Ok(s) => s.parse::<SocketAddr>()?,
            Err(std::env::VarError::NotPresent) => return Ok(None),
            Err(e) => return Err(e.into()),
        };
        if !address.ip().is_loopback() {
            return Err("Messenger mock must use loopback".into());
        }
        let client = reqwest::Client::builder()
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .retry(reqwest::retry::never())
            .timeout(Duration::from_secs(10))
            .build()?;
        Ok(Some(Self {
            client,
            endpoint: format!("http://{address}/messages"),
        }))
    }

    async fn send(&self, command: Outgoing) -> Option<Vec<u8>> {
        #[derive(serde::Deserialize)]
        struct Receipt {
            message_id: String,
        }
        let receipt: Receipt = self
            .client
            .post(&self.endpoint)
            .json(&command)
            .send()
            .await
            .ok()?
            .error_for_status()
            .ok()?
            .json()
            .await
            .ok()?;
        let mid = receipt.message_id.into_bytes();
        (!mid.is_empty() && mid.len() <= 255).then_some(mid)
    }

    pub async fn tick(&self, db: &MySqlPool, key: &LinkKey) -> sqlx::Result<bool> {
        let advanced = self.advance_one(db, key).await?;
        let drafted = draft_one(db).await?;
        Ok(advanced || drafted)
    }

    async fn advance_one(&self, db: &MySqlPool, key: &LinkKey) -> sqlx::Result<bool> {
        let row = sqlx::query("SELECT r.id,CAST(d.payload AS CHAR CHARACTER SET utf8mb4) AS payload,a.id AS approval,a.status AS decision
            FROM runs r JOIN run_steps d ON d.run_id=r.id AND d.action='messenger_draft' AND d.status='succeeded'
            LEFT JOIN run_steps s ON s.run_id=r.id AND s.action='messenger_reply' AND s.status='waiting'
            LEFT JOIN approvals a ON a.step_id=s.id AND a.revision=s.revision AND a.expires_at>UTC_TIMESTAMP(6)
            WHERE (r.status='running' OR (r.status='waiting_approval' AND (a.status='approved'
                OR (a.status='pending' AND EXISTS(SELECT 1 FROM messenger_messages n WHERE n.run_id=r.id AND n.author='customer'
                    AND n.id>CAST(d.payload->>'$.draft.latest_input' AS UNSIGNED))))))
            AND NOT EXISTS(SELECT 1 FROM messenger_messages m WHERE m.run_id=r.id AND m.author='agent')
            ORDER BY r.id LIMIT 1").fetch_optional(db).await?;
        let Some(row) = row else { return Ok(false) };
        let run = row.try_get("id")?;
        let payload: Value = serde_json::from_str(row.try_get("payload")?)
            .map_err(|e| sqlx::Error::Decode(Box::new(e)))?;
        let draft: DraftContext = serde_json::from_value(payload["draft"].clone())
            .map_err(|e| sqlx::Error::Decode(Box::new(e)))?;
        let answer = payload["assessment"]["answer"].as_str();
        let approval = row.try_get::<Option<u64>, _>("approval")?;
        let changed = if let Some(id) = approval {
            row.try_get::<Option<&str>, _>("decision")? == Some("approved")
                && dispatch::resume_reply(db, id, |cmd| self.send(cmd)).await? != Dispatch::Blocked
        } else if let Some(text) = answer {
            if draft.policy_mode == "required" {
                key.request(db, &draft, text).await?.is_some()
            } else {
                dispatch::dispatch_reply(db, &draft, text, |cmd| self.send(cmd)).await?
                    != Dispatch::Blocked
            }
        } else {
            false
        };
        if changed {
            return Ok(true);
        }
        // A competing worker may have already created an approval or crossed
        // the send boundary. Recheck both before changing the run.
        let mut tx = db.begin().await?;
        let expected = if approval.is_some() {
            "waiting_approval"
        } else {
            "running"
        };
        let active: Option<u64> = sqlx::query_scalar(
            "SELECT id FROM runs WHERE id=? AND status=? AND NOT EXISTS(
            SELECT 1 FROM messenger_messages WHERE run_id=runs.id AND author='agent') FOR UPDATE",
        )
        .bind(run)
        .bind(expected)
        .fetch_optional(tx.as_mut())
        .await?;
        if active.is_none() {
            return Ok(false);
        }
        let current = dispatch::current(&mut tx, run, expected).await?;
        if let Some(id) = approval {
            let same:Option<u64>=sqlx::query_scalar("SELECT a.id FROM approvals a JOIN run_steps s ON s.id=a.step_id
                AND s.revision=a.revision AND s.status='waiting' WHERE a.id=? AND a.status IN ('pending','approved')
                AND a.expires_at>UTC_TIMESTAMP(6) FOR UPDATE").bind(id).fetch_optional(tx.as_mut()).await?;
            if same.is_none() {
                return Ok(false);
            }
        }
        if current.as_ref() == Some(&draft) && answer.is_none() {
            let reason = payload["assessment"]["reason"]
                .as_str()
                .unwrap_or("Requires staff review");
            sqlx::query("UPDATE messenger_conversations SET mode='handoff',version=version+1,resume_at=NULL WHERE active_run_id=?")
                .bind(run).execute(tx.as_mut()).await?;
            sqlx::query("INSERT INTO messenger_transitions(conversation_id,version,mode,reason,occurred_at)
                SELECT id,version,'handoff',?,UTC_TIMESTAMP(6) FROM messenger_conversations WHERE active_run_id=?")
                .bind(reason).bind(run).execute(tx.as_mut()).await?;
            finish(&mut tx, run, "succeeded", "messenger_handoff").await?;
        } else {
            finish(&mut tx, run, "cancelled", "messenger_draft_unavailable").await?;
        }
        tx.commit().await?;
        Ok(true)
    }
}

pub(super) async fn requeue_followups(
    tx: &mut Transaction<'_, MySql>,
    run: u64,
) -> sqlx::Result<()> {
    sqlx::query("UPDATE messenger_messages m JOIN webhook_events e ON e.id=m.event_id
        JOIN run_steps s ON s.run_id=m.run_id AND s.action='messenger_draft'
        SET m.run_id=NULL,e.status='pending' WHERE m.run_id=? AND m.author='customer'
        AND m.id>CAST(COALESCE(s.payload->>'$.draft.latest_input',s.payload->>'$.latest_input') AS UNSIGNED)")
        .bind(run).execute(tx.as_mut()).await?;
    Ok(())
}

pub(super) async fn finish(
    tx: &mut Transaction<'_, MySql>,
    run: u64,
    status: &str,
    kind: &str,
) -> sqlx::Result<()> {
    if status != "succeeded" {
        // New messages that invalidated this draft must remain schedulable.
        requeue_followups(tx, run).await?;
        sqlx::query(
            "UPDATE approvals a JOIN run_steps s ON s.id=a.step_id SET a.status='superseded'
            WHERE s.run_id=? AND a.status='pending'",
        )
        .bind(run)
        .execute(tx.as_mut())
        .await?;
        sqlx::query("UPDATE run_steps SET status='cancelled' WHERE run_id=? AND status IN ('running','waiting','pending')")
            .bind(run).execute(tx.as_mut()).await?;
    }
    sqlx::query(
        "UPDATE runs SET status=?,finished_at=UTC_TIMESTAMP(6),last_seq=last_seq+1 WHERE id=?",
    )
    .bind(status)
    .bind(run)
    .execute(tx.as_mut())
    .await?;
    sqlx::query("INSERT INTO run_events(run_id,seq,kind,payload) SELECT id,last_seq,?,JSON_OBJECT() FROM runs WHERE id=?")
        .bind(kind).bind(run).execute(tx.as_mut()).await?;
    sqlx::query("UPDATE messenger_conversations SET active_run_id=NULL WHERE active_run_id=?")
        .bind(run)
        .execute(tx.as_mut())
        .await?;
    Ok(())
}

async fn draft_one(db: &MySqlPool) -> sqlx::Result<bool> {
    let mut tx = db.begin().await?;
    let slots: u16 = sqlx::query_scalar("SELECT max_parallel FROM settings FOR UPDATE")
        .fetch_one(tx.as_mut())
        .await?;
    let expired: Option<(u64, String, u32)> = sqlx::query_as(
        "SELECT r.id,r.status,r.tool_calls_used FROM worker_leases l JOIN runs r ON r.id=l.run_id
        WHERE l.kind='slot' AND l.holder='messenger_draft'
        AND l.expires_at<=UTC_TIMESTAMP(6) LIMIT 1 FOR UPDATE",
    )
    .fetch_optional(tx.as_mut())
    .await?;
    if let Some((run, state, used)) = expired {
        if state == "running" && used == 0 {
            sqlx::query("UPDATE runs SET status='queued' WHERE id=?")
                .bind(run)
                .execute(tx.as_mut())
                .await?;
            sqlx::query("UPDATE run_steps SET status='pending' WHERE run_id=? AND action='messenger_draft' AND status='running'")
                .bind(run).execute(tx.as_mut()).await?;
        } else if state == "running" {
            finish(&mut tx, run, "failed", "messenger_draft_interrupted").await?;
        }
        sqlx::query("DELETE FROM worker_leases WHERE kind='slot' AND run_id=?")
            .bind(run)
            .execute(tx.as_mut())
            .await?;
        tx.commit().await?;
        return Ok(true);
    }
    let used: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM worker_leases WHERE kind='slot' AND expires_at>UTC_TIMESTAMP(6)",
    )
    .fetch_one(tx.as_mut())
    .await?;
    if used >= i64::from(slots) {
        return Ok(false);
    }
    let job:Option<(u64,u64)>=sqlx::query_as("SELECT r.id,s.id FROM runs r JOIN run_steps s ON s.run_id=r.id
        WHERE r.status='queued' AND s.action='messenger_draft' AND s.status='pending' ORDER BY r.id LIMIT 1 FOR UPDATE SKIP LOCKED")
        .fetch_optional(tx.as_mut()).await?;
    let Some((run, step)) = job else {
        return Ok(false);
    };
    let generation = rand::random::<[u8; 16]>();
    sqlx::query(
        "INSERT INTO worker_leases(run_id,kind,holder,generation,process_info,expires_at)
        VALUES(?,'slot','messenger_draft',?,JSON_OBJECT(),UTC_TIMESTAMP(6)+INTERVAL 5 MINUTE)",
    )
    .bind(run)
    .bind(generation.as_slice())
    .execute(tx.as_mut())
    .await?;
    sqlx::query("UPDATE runs SET status='running' WHERE id=?")
        .bind(run)
        .execute(tx.as_mut())
        .await?;
    sqlx::query("UPDATE run_steps SET status='running' WHERE id=?")
        .bind(step)
        .execute(tx.as_mut())
        .await?;
    tx.commit().await?;
    let result = dispatch::assess_with_proof(db, run, Some(&generation)).await?;
    let mut tx = db.begin().await?;
    let owned=sqlx::query("DELETE FROM worker_leases WHERE run_id=? AND kind='slot' AND generation=? AND expires_at>UTC_TIMESTAMP(6)")
        .bind(run).bind(generation.as_slice()).execute(tx.as_mut()).await?.rows_affected();
    if owned == 0 {
        return Ok(false);
    }
    let state: String = sqlx::query_scalar("SELECT status FROM runs WHERE id=? FOR UPDATE")
        .bind(run)
        .fetch_one(tx.as_mut())
        .await?;
    if state != "running" {
        tx.commit().await?;
        return Ok(true);
    }
    let current = dispatch::current(&mut tx, run, "running").await?;
    if let Some((draft, result, proof)) = result.filter(|(d, _, _)| Some(d) == current.as_ref()) {
        let payload = json!({"draft":draft,"assessment":result,"source_proof":proof});
        sqlx::query(
            "UPDATE run_steps SET status='succeeded',payload=? WHERE id=? AND status='running'",
        )
        .bind(payload.to_string())
        .bind(step)
        .execute(tx.as_mut())
        .await?;
    } else {
        finish(&mut tx, run, "cancelled", "messenger_draft_unavailable").await?;
    }
    tx.commit().await?;
    Ok(true)
}
