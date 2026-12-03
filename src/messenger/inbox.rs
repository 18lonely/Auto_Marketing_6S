//! Ingestion after signature verification and Page mapping by the webhook adapter.
use sqlx::{Connection, MySqlPool, Row};

pub struct CustomerMessage<'a> {
    pub page_id: u64,
    pub recipient: &'a [u8],
    pub provider_mid: &'a [u8],
    pub occurred_ms: i64,
    pub text: &'a str,
}

/// Append an authenticated customer event. A message after the send boundary stays
/// unassigned for the next run. Replays return the already recorded message id.
pub async fn record_customer_message(
    pool: &MySqlPool,
    event: CustomerMessage<'_>,
) -> sqlx::Result<u64> {
    if event.recipient.is_empty()
        || event.provider_mid.is_empty()
        || event.provider_mid.len() > 255
        || event.recipient.len() > 255
    {
        return Err(sqlx::Error::Protocol(
            "invalid Messenger identifiers".into(),
        ));
    }
    let start = std::time::Instant::now();
    let mut conn = pool.acquire().await?;
    if std::env::var_os("AUTOMARKETING_POOL_TIMING").is_some() {
        eprintln!("inbox_pool_wait_us={}", start.elapsed().as_micros());
    }
    let mut tx = conn.begin().await?;
    let conversation = sqlx::query(
        "INSERT INTO messenger_conversations(page_id,psid) VALUES(?,?)
        ON DUPLICATE KEY UPDATE id=LAST_INSERT_ID(id)",
    )
    .bind(event.page_id)
    .bind(event.recipient)
    .execute(tx.as_mut())
    .await?
    .last_insert_id();
    let webhook=sqlx::query("INSERT INTO webhook_events(page_id,event_key,topic,payload,status)
        VALUES(?,?,'message',JSON_OBJECT(),'pending') ON DUPLICATE KEY UPDATE id=LAST_INSERT_ID(id)")
        .bind(event.page_id).bind(event.provider_mid).execute(tx.as_mut()).await?.last_insert_id();
    if let Some(existing) =
        sqlx::query("SELECT id,conversation_id FROM messenger_messages WHERE event_id=? FOR UPDATE")
            .bind(webhook)
            .fetch_optional(tx.as_mut())
            .await?
    {
        if existing.try_get::<u64, _>("conversation_id")? != conversation {
            return Err(sqlx::Error::Protocol(
                "event already bound to another conversation".into(),
            ));
        }
        let id = existing.try_get("id")?;
        tx.commit().await?;
        return Ok(id);
    }
    let occurred_us = event
        .occurred_ms
        .checked_mul(1000)
        .ok_or_else(|| sqlx::Error::Protocol("invalid event time".into()))?;
    let run:Option<u64>=sqlx::query_scalar("SELECT r.id FROM messenger_conversations c
        JOIN runs r ON c.active_run_id=r.id WHERE c.id=? AND c.mode='auto' AND r.status IN ('queued','running','waiting_approval')
        AND (c.enabled_since IS NULL OR TIMESTAMPDIFF(MICROSECOND,'1970-01-01',c.enabled_since)<=?)
        AND NOT EXISTS(SELECT 1 FROM messenger_messages m WHERE m.conversation_id=c.id AND
          (m.author='unknown' OR m.status IN ('sending','reconcile') OR (m.author='agent' AND m.run_id=r.id))) FOR UPDATE")
        .bind(conversation).bind(occurred_us)
        .fetch_optional(tx.as_mut()).await?;
    let id=sqlx::query("INSERT INTO messenger_messages(conversation_id,event_id,meta_mid,author,run_id,occurred_at,content,status)
        VALUES(?,?,?,'customer',?,TIMESTAMPADD(MICROSECOND,?,CAST('1970-01-01' AS DATETIME)),JSON_OBJECT('text',?),'received')")
        .bind(conversation).bind(webhook).bind(event.provider_mid).bind(run)
        .bind(occurred_us)
        .bind(event.text).execute(tx.as_mut()).await?.last_insert_id();
    // Unassigned inputs remain pending for scheduling. Neither branch invokes a provider.
    if let Some(run) = run {
        sqlx::query("UPDATE webhook_events SET status='processed' WHERE id=?")
            .bind(webhook)
            .execute(tx.as_mut())
            .await?;
        // A replay returns above. Only fresh input invalidates an unstarted draft.
        sqlx::query("UPDATE run_steps d JOIN run_steps p ON p.run_id=d.run_id
            SET d.status='waiting',p.status='pending' WHERE d.run_id=? AND d.action='messenger_draft'
            AND d.status='pending' AND p.action='messenger_prepare_inputs' AND p.status='succeeded'")
            .bind(run).execute(tx.as_mut()).await?;
    }
    tx.commit().await?;
    Ok(id)
}
