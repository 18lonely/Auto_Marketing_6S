//! Admission for immediate, webhook-triggered Messenger replies.
use crate::storage::reserve_tool_call;
use sqlx::{MySql, MySqlPool, Row, Transaction};
use std::future::Future;

/// Captured by the worker before drafting. The CLI never supplies routing fields.
#[derive(Debug, PartialEq, Eq)]
pub struct DraftContext {
    run: u64,
    conversation: u64,
    conversation_version: u64,
    route_version: u64,
    latest_input: u64,
    page: String,
    psid: Vec<u8>,
}

pub struct Outgoing {
    pub message_id: u64,
    pub page: String,
    pub psid: Vec<u8>,
    pub text: String,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Dispatch {
    Blocked,
    Accepted,
    Reconcile,
}

async fn current(tx: &mut Transaction<'_, MySql>, run: u64) -> sqlx::Result<Option<DraftContext>> {
    // Webhook ingestion and handoff writers must also lock the conversation
    // before changing its messages. Lock the grant so revocation is serialized.
    let row = sqlx::query(include_str!("reply_route.sql"))
        .bind(run)
        .fetch_optional(tx.as_mut())
        .await?;
    let Some(row) = row else {
        return Ok(None);
    };
    let conversation: u64 = row.try_get("conversation")?;
    let latest = sqlx::query(
        "SELECT id, run_id, occurred_at BETWEEN UTC_TIMESTAMP(6) - INTERVAL 24 HOUR AND UTC_TIMESTAMP(6) AS in_window
         FROM messenger_messages WHERE conversation_id=? AND author='customer' ORDER BY id DESC LIMIT 1 FOR UPDATE")
        .bind(conversation).fetch_optional(tx.as_mut()).await?;
    let Some(latest) = latest else {
        return Ok(None);
    };
    if latest.try_get::<Option<u64>, _>("run_id")? != Some(run)
        || !latest.try_get::<bool, _>("in_window")?
    {
        return Ok(None);
    }
    let conflict: Option<u64> = sqlx::query_scalar(
        "SELECT id FROM messenger_messages WHERE conversation_id=? AND
         (author='unknown' OR status IN ('sending','reconcile') OR (author='agent' AND run_id=?)) LIMIT 1 FOR UPDATE")
        .bind(conversation).bind(run).fetch_optional(tx.as_mut()).await?;
    if conflict.is_some() {
        return Ok(None);
    }
    Ok(Some(DraftContext {
        run,
        conversation,
        conversation_version: row.try_get("conversation_version")?,
        route_version: row.try_get("route_version")?,
        latest_input: latest.try_get("id")?,
        page: row.try_get("meta_page_id")?,
        psid: row.try_get("psid")?,
    }))
}

pub async fn begin_draft(pool: &MySqlPool, run: u64) -> sqlx::Result<Option<DraftContext>> {
    let mut tx = pool.begin().await?;
    let draft = current(&mut tx, run).await?;
    tx.commit().await?;
    Ok(draft)
}

/// The transfer of send authority is the commit of the sending record. Only
/// its winner calls the provider. None means the outcome needs reconciliation.
pub async fn dispatch_reply<F, Fut>(
    pool: &MySqlPool,
    draft: &DraftContext,
    text: &str,
    send: F,
) -> sqlx::Result<Dispatch>
where
    F: FnOnce(Outgoing) -> Fut,
    Fut: Future<Output = Option<Vec<u8>>>,
{
    let mut tx = pool.begin().await?;
    if text.trim().is_empty()
        || current(&mut tx, draft.run).await?.as_ref() != Some(draft)
        || !reserve_tool_call(&mut tx, draft.run).await?
    {
        tx.rollback().await?;
        return Ok(Dispatch::Blocked);
    }
    let id = sqlx::query(
        "INSERT INTO messenger_messages(conversation_id,author,run_id,occurred_at,content,status)
         VALUES(?,'agent',?,UTC_TIMESTAMP(6),JSON_OBJECT('text',?,'reply_to',?),'sending')",
    )
    .bind(draft.conversation)
    .bind(draft.run)
    .bind(text)
    .bind(draft.latest_input)
    .execute(tx.as_mut())
    .await?
    .last_insert_id();
    tx.commit().await?;
    let receipt = send(Outgoing {
        message_id: id,
        page: draft.page.clone(),
        psid: draft.psid.clone(),
        text: text.to_owned(),
    })
    .await;
    let receipt = receipt.filter(|value| !value.is_empty() && value.len() <= 255);
    let (status, result) = if receipt.is_some() {
        ("accepted", Dispatch::Accepted)
    } else {
        ("reconcile", Dispatch::Reconcile)
    };
    let mut finish = pool.begin().await?;
    let updated = sqlx::query(
        "UPDATE messenger_messages SET status=?, meta_mid=? WHERE id=? AND status='sending'",
    )
    .bind(status)
    .bind(receipt.as_deref())
    .bind(id)
    .execute(finish.as_mut())
    .await?
    .rows_affected();
    if updated != 1 {
        // Another writer has already handled this message. Do not report an
        // unverified receipt or regress an echo that has advanced the state.
        let confirmed: bool = sqlx::query_scalar(
            "SELECT status IN ('accepted','delivered','read') AND meta_mid IS NOT NULL AND (? IS NULL OR meta_mid=?) FROM messenger_messages WHERE id=?")
            .bind(receipt.as_deref()).bind(receipt.as_deref()).bind(id).fetch_one(finish.as_mut()).await?;
        finish.commit().await?;
        return Ok(if confirmed {
            Dispatch::Accepted
        } else {
            Dispatch::Reconcile
        });
    }
    if result == Dispatch::Reconcile {
        sqlx::query("UPDATE runs SET status='reconcile' WHERE id=? AND status='running'")
            .bind(draft.run)
            .execute(finish.as_mut())
            .await?;
    }
    finish.commit().await?;
    Ok(result)
}
