use super::{ApiError, DENIED};
use crate::messenger::{
    inbox::{CustomerMessage, record_customer_message},
    recovery::{Echo, record_echo_at},
};
use axum::{
    body::Bytes,
    extract::{Query, State},
    http::{HeaderMap, StatusCode},
};
use hmac::{Hmac, Mac};
use serde::Deserialize;
use serde_json::Value;
use sha2::Sha256;
use sqlx::MySqlPool;

const INVALID: ApiError = ApiError(
    StatusCode::BAD_REQUEST,
    "invalid_event",
    "Invalid Messenger event",
);
fn setting(name: &str) -> Result<String, ApiError> {
    std::env::var(name)
        .ok()
        .filter(|s| !s.is_empty())
        .ok_or(ApiError(
            StatusCode::SERVICE_UNAVAILABLE,
            "webhook_unconfigured",
            "Webhook unavailable",
        ))
}
#[derive(Deserialize)]
pub(super) struct Verify {
    #[serde(rename = "hub.mode")]
    mode: String,
    #[serde(rename = "hub.verify_token")]
    token: String,
    #[serde(rename = "hub.challenge")]
    challenge: String,
}
pub(super) async fn verify(Query(q): Query<Verify>) -> Result<String, ApiError> {
    if q.mode != "subscribe" || q.token != setting("AUTOMARKETING_META_VERIFY_TOKEN")? {
        return Err(DENIED);
    }
    Ok(q.challenge)
}

pub(super) async fn receive(
    State(db): State<MySqlPool>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<StatusCode, ApiError> {
    let secret = setting("AUTOMARKETING_META_APP_SECRET")?;
    let app = setting("AUTOMARKETING_META_APP_ID")?;
    let mut mac = Hmac::<Sha256>::new_from_slice(secret.as_bytes())
        .expect("HMAC accepts arbitrary key length");
    let sig = headers
        .get("x-hub-signature-256")
        .and_then(|h| h.to_str().ok())
        .and_then(|s| s.strip_prefix("sha256="))
        .ok_or(DENIED)?;
    let mut signature = [0; 32];
    hex::decode_to_slice(sig, &mut signature).map_err(|_| DENIED)?;
    mac.update(&body);
    mac.verify_slice(&signature).map_err(|_| DENIED)?;
    let payload: Value = serde_json::from_slice(&body).map_err(|_| INVALID)?;
    if payload["object"] != "page" {
        return Err(INVALID);
    }
    for entry in payload["entry"].as_array().ok_or(INVALID)? {
        let page = identifier(&entry["id"])?;
        for event in entry["messaging"].as_array().ok_or(INVALID)? {
            let message = &event["message"];

            let sender = identifier(&event["sender"]["id"])?;
            let recipient = identifier(&event["recipient"]["id"])?;
            if event.get("delivery").is_some() || event.get("read").is_some() {
                if sender == page
                    || recipient != page
                    || !message.is_null()
                    || (event.get("delivery").is_some() && event.get("read").is_some())
                {
                    return Err(INVALID);
                }
                let topic = if event.get("delivery").is_some() {
                    "delivery"
                } else {
                    "read"
                };
                let receipt = &event[topic];
                let mids: Vec<&str> = match receipt.get("mids") {
                    Some(value) if topic == "delivery" => value
                        .as_array()
                        .ok_or(INVALID)?
                        .iter()
                        .map(identifier)
                        .collect::<Result<_, _>>()?,
                    Some(_) => return Err(INVALID),
                    None => Vec::new(),
                };
                let watermark = receipt
                    .get("watermark")
                    .map(|w| w.as_u64().filter(|v| *v > 0).ok_or(INVALID))
                    .transpose()?;
                if mids.is_empty() && watermark.is_none() {
                    return Err(INVALID);
                }
                crate::messenger::receipts::record(&db, page, sender, topic, &mids, watermark)
                    .await?;
                continue;
            }
            let mid = identifier(&message["mid"])?;
            let text = message["text"].as_str();
            if message["is_echo"] == true && sender == page {
                let own_app = message["app_id"].as_str() == Some(app.as_str())
                    || message["app_id"]
                        .as_u64()
                        .is_some_and(|id| id.to_string() == app);
                let command = message["metadata"]
                    .as_str()
                    .and_then(|s| s.strip_prefix("automarketing:"))
                    .and_then(|s| s.parse::<u64>().ok())
                    .filter(|_| own_app);
                record_echo_at(
                    &db,
                    Echo {
                        page,
                        recipient,
                        mid,
                        text,
                        command,
                    },
                    event["timestamp"].as_u64().filter(|v| *v > 0),
                )
                .await?;
            } else if recipient == page
                && sender != page
                && message["is_echo"] != true
                && message["attachments"].is_null()
            {
                let text = text.ok_or(INVALID)?;
                let ms = event["timestamp"]
                    .as_i64()
                    .filter(|ms| *ms >= 0)
                    .ok_or(INVALID)?;
                let id: Option<u64> =
                    sqlx::query_scalar("SELECT id FROM pages WHERE BINARY meta_page_id=?")
                        .bind(page)
                        .fetch_optional(&db)
                        .await?;
                if let Some(id) = id {
                    record_customer_message(
                        &db,
                        CustomerMessage {
                            page_id: id,
                            recipient: sender.as_bytes(),
                            provider_mid: mid.as_bytes(),
                            occurred_ms: ms,
                            text,
                        },
                    )
                    .await?;
                }
            } else {
                return Err(INVALID);
            }
        }
    }
    Ok(StatusCode::OK)
}
fn identifier(v: &Value) -> Result<&str, ApiError> {
    v.as_str()
        .filter(|s| !s.is_empty() && s.len() <= 255)
        .ok_or(INVALID)
}
