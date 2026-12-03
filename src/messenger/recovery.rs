use super::dispatch::{Dispatch, finish_in_tx};
use sqlx::{MySql, MySqlPool, Row, Transaction};

/// One transaction moves a stale send and its step/run to reconciliation.
/// No provider call or lease takeover is needed to flag the uncertain outcome.
pub async fn flag_abandoned_send(db: &MySqlPool) -> sqlx::Result<bool> {
    let mut tx = db.begin().await?;
    let row = sqlx::query(
        "SELECT m.id,m.run_id,CAST(NULLIF(m.content->>'$.step','null') AS UNSIGNED) AS step
        FROM messenger_messages m JOIN runs r ON r.id=m.run_id
        LEFT JOIN worker_leases l ON l.run_id=r.id AND l.kind='slot'
        WHERE m.author='agent' AND m.status='sending' AND m.meta_mid IS NULL
        AND m.occurred_at <= UTC_TIMESTAMP(6)-INTERVAL 30 SECOND
        AND (l.id IS NULL OR l.expires_at<=UTC_TIMESTAMP(6))
        ORDER BY m.id LIMIT 1 FOR UPDATE OF m,r SKIP LOCKED",
    )
    .fetch_optional(tx.as_mut())
    .await?;
    let Some(row) = row else { return Ok(false) };
    let run: u64 = row.try_get("run_id")?;
    let message: u64 = row.try_get("id")?;
    let step: Option<u64> = row.try_get("step")?;
    // Recheck under the lease lock: its holder may have renewed during the scan.
    let live: Option<bool> = sqlx::query_scalar(
        "SELECT expires_at>UTC_TIMESTAMP(6) FROM worker_leases
        WHERE run_id=? AND kind='slot' FOR UPDATE",
    )
    .bind(run)
    .fetch_optional(tx.as_mut())
    .await?;
    if live == Some(true) {
        return Ok(false);
    }
    finish_in_tx(&mut tx, message, run, step, None).await?;
    sqlx::query("UPDATE runs SET last_seq=last_seq+1 WHERE id=?")
        .bind(run)
        .execute(tx.as_mut())
        .await?;
    sqlx::query("INSERT INTO run_events(run_id,seq,step_id,kind,payload)
        SELECT id,last_seq,?,'messenger_send_interrupted',JSON_OBJECT('message_id',?) FROM runs WHERE id=?")
        .bind(step).bind(message).bind(run).execute(tx.as_mut()).await?;
    tx.commit().await?;
    Ok(true)
}

pub struct Echo<'a> {
    pub page: &'a str,
    pub recipient: &'a str,
    pub mid: &'a str,
    pub text: Option<&'a str>,
    /// Present only for an echo from the configured application with our command metadata.
    pub command: Option<u64>,
}

pub async fn record_echo(db: &MySqlPool, echo: Echo<'_>) -> sqlx::Result<()> {
    record_echo_at(db, echo, None).await
}
pub async fn record_echo_at(
    db: &MySqlPool,
    echo: Echo<'_>,
    provider_ms: Option<u64>,
) -> sqlx::Result<()> {
    let mut tx = db.begin().await?;
    let page: Option<u64> = sqlx::query_scalar("SELECT id FROM pages WHERE BINARY meta_page_id=?")
        .bind(echo.page)
        .fetch_optional(tx.as_mut())
        .await?;
    let Some(page) = page else { return Ok(()) };
    let conv = sqlx::query(
        "INSERT INTO messenger_conversations(page_id,psid) VALUES(?,?)
        ON DUPLICATE KEY UPDATE id=LAST_INSERT_ID(id)",
    )
    .bind(page)
    .bind(echo.recipient.as_bytes())
    .execute(tx.as_mut())
    .await?
    .last_insert_id();
    let mut evidence = serde_json::json!({"kind":"messenger_echo","conversation":conv,"mid":echo.mid,"text":echo.text,"command":echo.command});
    if let Some(ms) = provider_ms {
        evidence["provider_ms"] = ms.into();
    }
    let payload = evidence.to_string();
    let event=sqlx::query("INSERT INTO webhook_events(page_id,event_key,topic,payload,status)
        VALUES(?,CONCAT('echo:',SHA2(?,256)),'message',?,'pending') ON DUPLICATE KEY UPDATE id=LAST_INSERT_ID(id)")
        .bind(page).bind(echo.mid).bind(&payload).execute(tx.as_mut()).await?.last_insert_id();
    // A replay may add a provider timestamp to an echo stored by an older worker.
    if let Some(ms) = provider_ms {
        sqlx::query(
            "UPDATE webhook_events SET payload=JSON_SET(payload,'$.provider_ms',?)
            WHERE id=? AND payload->'$.provider_ms' IS NULL
            AND payload=JSON_REMOVE(CAST(? AS JSON),'$.provider_ms')",
        )
        .bind(ms)
        .bind(event)
        .bind(&payload)
        .execute(tx.as_mut())
        .await?;
    }
    // Once recorded, a replay must describe the original command and conversation.
    let pending: bool = sqlx::query_scalar(
        "SELECT status='pending' AND JSON_REMOVE(payload,'$.provider_ms')=JSON_REMOVE(CAST(? AS JSON),'$.provider_ms') FROM webhook_events WHERE id=?",
    )
    .bind(&payload)
    .bind(event)
    .fetch_one(tx.as_mut())
    .await?;
    if pending && apply_echo(&mut tx, &echo, conv, event).await? {
        sqlx::query("UPDATE webhook_events SET status='processed' WHERE id=?")
            .bind(event)
            .execute(tx.as_mut())
            .await?;
    }
    tx.commit().await?;
    Ok(())
}

async fn apply_echo(
    tx: &mut Transaction<'_, MySql>,
    echo: &Echo<'_>,
    conv: u64,
    event: u64,
) -> sqlx::Result<bool> {
    // MID already recorded from the original provider response, including late echoes.
    let existing: Option<u64> = sqlx::query_scalar(
        "SELECT id FROM messenger_messages WHERE conversation_id=? AND meta_mid=? FOR UPDATE",
    )
    .bind(conv)
    .bind(echo.mid.as_bytes())
    .fetch_optional(tx.as_mut())
    .await?;
    if existing.is_some() {
        return Ok(true);
    }
    if let (Some(command), Some(text)) = (echo.command, echo.text) {
        let row = sqlx::query(
            "SELECT run_id,CAST(NULLIF(content->>'$.step','null') AS UNSIGNED) AS step
          FROM messenger_messages WHERE id=? AND conversation_id=? AND author='agent'
          AND meta_mid IS NULL AND status IN ('sending','reconcile') AND BINARY content->>'$.page'=?
          AND UNHEX(content->>'$.recipient_hex')=? AND BINARY content->>'$.text'=? FOR UPDATE",
        )
        .bind(command)
        .bind(conv)
        .bind(echo.page)
        .bind(echo.recipient.as_bytes())
        .bind(text)
        .fetch_optional(tx.as_mut())
        .await?;
        if let Some(row) = row {
            let result = finish_in_tx(
                tx,
                command,
                row.try_get("run_id")?,
                row.try_get("step")?,
                Some(echo.mid.as_bytes().to_vec()),
            )
            .await?;
            if result == Dispatch::Accepted {
                sqlx::query("UPDATE messenger_messages SET event_id=? WHERE id=?")
                    .bind(event)
                    .bind(command)
                    .execute(tx.as_mut())
                    .await?;
                return Ok(true);
            }
        }
    }
    Ok(false)
}
