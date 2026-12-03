//! Signed delivery/read events never schedule a run. Keep the proof even when the
//! provider MID or timestamped echo arrives after the receipt.
use serde_json::json;
use sqlx::{MySqlPool, Row};

pub async fn record(
    db: &MySqlPool,
    page: &str,
    psid: &str,
    topic: &str,
    mids: &[&str],
    watermark: Option<u64>,
) -> sqlx::Result<()> {
    let mut tx = db.begin().await?;
    let page: Option<u64> = sqlx::query_scalar("SELECT id FROM pages WHERE BINARY meta_page_id=?")
        .bind(page)
        .fetch_optional(tx.as_mut())
        .await?;
    let Some(page) = page else { return Ok(()) };
    // Split a list so a missing MID can remain pending independently.
    let mut proofs: Vec<_> = mids
        .iter()
        .map(|mid| json!({"psid":psid,"mid":mid}))
        .collect();
    if let Some(ms) = watermark {
        proofs.push(json!({"psid":psid,"watermark":ms}));
    }
    sqlx::query(
        "INSERT INTO webhook_events(page_id,event_key,topic,payload,status)
        SELECT ?,CONCAT('receipt:',?,':',SHA2(j.proof,256)),?,j.proof,'pending'
        FROM JSON_TABLE(?, '$[*]' COLUMNS(proof JSON PATH '$')) j
        ON DUPLICATE KEY UPDATE id=webhook_events.id",
    )
    .bind(page)
    .bind(topic)
    .bind(topic)
    .bind(json!(proofs).to_string())
    .execute(tx.as_mut())
    .await?;
    tx.commit().await
}

/// Re-evaluate durable watermarks for later echoes as well as new receipts.
/// Never use local command creation time as provider send time.
pub async fn reconcile_one(db: &MySqlPool) -> sqlx::Result<bool> {
    let mut tx = db.begin().await?;
    // Start from each proof and resolve its indexed (page_id, psid) conversation.
    // A message-first plan revisits the Page's receipt history for each message.
    let hit=sqlx::query("SELECT STRAIGHT_JOIN e.id AS event,m.id AS message,e.topic
        FROM webhook_events e
        JOIN messenger_conversations c ON c.page_id=e.page_id AND c.psid=BINARY e.payload->>'$.psid'
        JOIN messenger_messages m ON m.conversation_id=c.id AND m.author IN ('agent','staff')
            AND m.status IN ('accepted','delivered','read') AND m.meta_mid IS NOT NULL
        LEFT JOIN webhook_events echo ON echo.page_id=c.page_id AND echo.event_key=CONCAT('echo:',SHA2(m.meta_mid,256))
            AND echo.topic='message' AND echo.payload->>'$.kind'='messenger_echo'
            AND echo.payload->>'$.conversation'=CAST(c.id AS CHAR) AND BINARY echo.payload->>'$.mid'=m.meta_mid
        WHERE e.topic IN ('delivery','read') AND e.status IN ('pending','processed')
          AND (m.meta_mid=BINARY e.payload->>'$.mid' OR
              (JSON_TYPE(e.payload->'$.watermark') IN ('INTEGER','UNSIGNED INTEGER')
               AND JSON_TYPE(echo.payload->'$.provider_ms') IN ('INTEGER','UNSIGNED INTEGER')
               AND CAST(echo.payload->>'$.provider_ms' AS UNSIGNED)<=CAST(e.payload->>'$.watermark' AS UNSIGNED)))
          AND (e.status='pending' OR m.status='accepted' OR (m.status='delivered' AND e.topic='read'))
        ORDER BY e.id,m.id LIMIT 1 FOR UPDATE OF e,m SKIP LOCKED")
        .fetch_optional(tx.as_mut()).await?;
    let Some(hit) = hit else { return Ok(false) };
    let event: u64 = hit.try_get("event")?;
    let message: u64 = hit.try_get("message")?;
    let read = hit.try_get::<&str, _>("topic")? == "read";
    sqlx::query("UPDATE messenger_messages SET status=CASE WHEN status='read' OR ? THEN 'read' ELSE 'delivered' END,
        content=JSON_SET(content,?,?) WHERE id=?")
        .bind(read).bind(if read {"$.read_event"} else {"$.delivery_event"}).bind(event).bind(message).execute(tx.as_mut()).await?;
    sqlx::query("UPDATE webhook_events SET status='processed' WHERE id=?")
        .bind(event)
        .execute(tx.as_mut())
        .await?;
    tx.commit().await?;
    Ok(true)
}
