use serde_json::json;
use sqlx::{MySqlPool, Row};

/// The conversation lock is also held by webhook ingestion. Publish the run,
/// its inputs and the first unit of work together so a restart can resume it.
pub async fn admit_one(db: &MySqlPool) -> sqlx::Result<bool> {
    let mut tx = db.begin().await?;
    let Some(row) = sqlx::query(include_str!("admit_reply.sql"))
        .fetch_optional(tx.as_mut())
        .await?
    else {
        return Ok(false);
    };
    let conversation: u64 = row.try_get("conversation")?;
    let first: u64 = row.try_get("first_message")?;
    // The reply path reserves one tool call for assessment and one for delivery.
    let run = sqlx::query("INSERT INTO runs(workflow_id,initiator_id,agent_id,revision_id,
        cli_version,model,reasoning_level,trigger_kind,webhook_event_id,snapshot,status,tool_call_limit,last_seq)
        VALUES(?,?,?,?,?,?,?,'message',?,?,'queued',2,1)")
        .bind(row.try_get::<u64,_>("workflow")?).bind(row.try_get::<u64,_>("creator_id")?)
        .bind(row.try_get::<u64,_>("agent_id")?).bind(row.try_get::<u64,_>("revision_id")?)
        .bind(row.try_get::<String,_>("cli_version")?).bind(row.try_get::<String,_>("model")?)
        .bind(row.try_get::<Option<String>,_>("reasoning_level")?).bind(row.try_get::<u64,_>("first_event")?)
        .bind(row.try_get::<String,_>("snapshot")?).execute(tx.as_mut()).await?.last_insert_id();
    sqlx::query("UPDATE messenger_conversations SET active_run_id=? WHERE id=?")
        .bind(run)
        .bind(conversation)
        .execute(tx.as_mut())
        .await?;
    sqlx::query("UPDATE messenger_messages m JOIN webhook_events e ON e.id=m.event_id
        JOIN messenger_conversations c ON c.id=m.conversation_id AND c.page_id=e.page_id
        SET m.run_id=?, e.status='processed' WHERE c.id=? AND m.run_id IS NULL AND m.author='customer'
        AND e.status='pending' AND e.topic='message' AND (m.id=? OR
        (m.occurred_at BETWEEN UTC_TIMESTAMP(6)-INTERVAL 24 HOUR AND UTC_TIMESTAMP(6)
        AND (c.enabled_since IS NULL OR m.occurred_at>=c.enabled_since)))")
        .bind(run).bind(conversation).bind(first).execute(tx.as_mut()).await?;
    sqlx::query("INSERT INTO run_steps(run_id,position,action,payload,status)
        VALUES(?,1,'messenger_prepare_inputs',JSON_OBJECT('conversation',?,'first_message',?),'pending')")
        .bind(run).bind(conversation).bind(first).execute(tx.as_mut()).await?;
    sqlx::query(
        "INSERT INTO run_events(run_id,seq,kind,payload)
        VALUES(?,1,'messenger_inputs_queued',JSON_OBJECT())",
    )
    .bind(run)
    .execute(tx.as_mut())
    .await?;
    tx.commit().await?;
    Ok(true)
}

/// Claim the database-only preparation step. Its result and the draft job are
/// committed together. No model process or external delivery is started here.
pub async fn prepare_one(db: &MySqlPool) -> sqlx::Result<bool> {
    let mut tx = db.begin().await?;
    let job: Option<(u64, u64)> = sqlx::query_as(
        "SELECT r.id,s.id FROM runs r JOIN run_steps s ON s.run_id=r.id
        WHERE r.status='queued' AND s.action='messenger_prepare_inputs' AND s.status='pending'
        ORDER BY r.id LIMIT 1 FOR UPDATE SKIP LOCKED",
    )
    .fetch_optional(tx.as_mut())
    .await?;
    let Some((run, step)) = job else {
        return Ok(false);
    };
    let draft = super::dispatch::current(&mut tx, run, "queued").await?;
    let (status, kind) = if let Some(draft) = draft {
        let payload = json!(draft).to_string();
        sqlx::query(
            "INSERT INTO run_steps(run_id,position,action,payload,status)
            VALUES(?,2,'messenger_draft',?,'pending')
            ON DUPLICATE KEY UPDATE payload=?,revision=revision+1,status='pending'",
        )
        .bind(run)
        .bind(&payload)
        .bind(&payload)
        .execute(tx.as_mut())
        .await?;
        ("succeeded", "messenger_inputs_prepared")
    } else {
        sqlx::query("UPDATE run_steps SET status='cancelled' WHERE run_id=? AND action='messenger_draft' AND status='waiting'")
            .bind(run).execute(tx.as_mut()).await?;
        sqlx::query("UPDATE runs SET status='cancelled',finished_at=UTC_TIMESTAMP(6) WHERE id=?")
            .bind(run)
            .execute(tx.as_mut())
            .await?;
        sqlx::query("UPDATE messenger_conversations SET active_run_id=NULL WHERE active_run_id=?")
            .bind(run)
            .execute(tx.as_mut())
            .await?;
        ("cancelled", "messenger_inputs_unavailable")
    };
    sqlx::query("UPDATE run_steps SET status=? WHERE id=?")
        .bind(status)
        .bind(step)
        .execute(tx.as_mut())
        .await?;
    sqlx::query("UPDATE runs SET last_seq=last_seq+1 WHERE id=?")
        .bind(run)
        .execute(tx.as_mut())
        .await?;
    sqlx::query(
        "INSERT INTO run_events(run_id,seq,step_id,kind,payload)
        SELECT id,last_seq,?,?,JSON_OBJECT() FROM runs WHERE id=?",
    )
    .bind(step)
    .bind(kind)
    .bind(run)
    .execute(tx.as_mut())
    .await?;
    tx.commit().await?;
    Ok(true)
}
