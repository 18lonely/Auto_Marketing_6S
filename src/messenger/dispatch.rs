//! Admission for webhook-triggered Messenger replies.
pub(crate) mod approval;
use crate::storage::reserve_tool_call;
pub use approval::{
    approve_reply, expire_next_reply, reject_reply, request_approval, resume_reply, revise_reply,
};
use sqlx::{MySql, MySqlPool, Row, Transaction};
use std::future::Future;

/// Captured by the worker before drafting. The CLI never supplies routing fields.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct DraftContext {
    run: u64,
    conversation: u64,
    revision_id: u64,
    pub(super) policy_mode: String,
    approver_id: Option<u64>,
    conversation_version: u64,
    route_version: u64,
    latest_input: u64,
    page: String,
    psid: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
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

pub(super) async fn current(
    tx: &mut Transaction<'_, MySql>,
    run: u64,
    status: &str,
) -> sqlx::Result<Option<DraftContext>> {
    // Webhook ingestion and handoff writers must also lock the conversation
    // before changing its messages. Lock the grant so revocation is serialized.
    let row = sqlx::query(include_str!("reply_route.sql"))
        .bind(run)
        .bind(status)
        .fetch_optional(tx.as_mut())
        .await?;
    let Some(row) = row else {
        return Ok(None);
    };
    let conversation: u64 = row.try_get("conversation")?;
    let latest = sqlx::query(
        "SELECT id, run_id, occurred_at BETWEEN UTC_TIMESTAMP(6) - INTERVAL 24 HOUR AND UTC_TIMESTAMP(6) AS in_window
         FROM messenger_messages WHERE conversation_id=? AND author='customer'
         AND occurred_at>=COALESCE((SELECT enabled_since FROM messenger_conversations WHERE id=conversation_id),'1000-01-01')
         ORDER BY id DESC LIMIT 1 FOR UPDATE")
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
    let unresolved: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM webhook_events e
        JOIN messenger_conversations c ON c.page_id=e.page_id AND c.id=?
        WHERE e.status='pending' AND e.payload->>'$.kind'='messenger_echo'
        AND e.payload->>'$.conversation'=CAST(c.id AS CHAR)
        AND NOT EXISTS(SELECT 1 FROM messenger_messages m WHERE m.conversation_id=c.id
            AND m.author='agent' AND m.meta_mid=BINARY e.payload->>'$.mid'))",
    )
    .bind(conversation)
    .fetch_one(tx.as_mut())
    .await?;
    if unresolved {
        return Ok(None);
    }
    let latest_input = latest.try_get("id")?;
    let proof: Option<String> = sqlx::query_scalar("SELECT CAST(payload->>'$.source_proof' AS CHAR CHARACTER SET utf8mb4)
        FROM run_steps WHERE run_id=? AND action='messenger_draft' AND status='succeeded' AND payload->>'$.source_proof' IS NOT NULL")
        .bind(run).fetch_optional(tx.as_mut()).await?;
    if let Some(proof) = proof {
        let Some((_, prepared)) = prepare_input(tx, run, latest_input).await? else {
            return Ok(None);
        };
        if prepared.fingerprint()? != proof {
            return Ok(None);
        }
    }
    Ok(Some(DraftContext {
        run,
        conversation,
        revision_id: row.try_get("revision_id")?,
        policy_mode: row.try_get("policy_mode")?,
        approver_id: row.try_get("approver_id")?,
        conversation_version: row.try_get("conversation_version")?,
        route_version: row.try_get("route_version")?,
        latest_input,
        page: row.try_get("meta_page_id")?,
        psid: row.try_get("psid")?,
    }))
}

pub async fn begin_draft(pool: &MySqlPool, run: u64) -> sqlx::Result<Option<DraftContext>> {
    let mut tx = pool.begin().await?;
    let draft = current(&mut tx, run, "running").await?;
    tx.commit().await?;
    Ok(draft)
}

/// Evaluate the current customer's input with the same read-only decision used by Page tests.
pub async fn assess_draft(
    pool: &MySqlPool,
    run: u64,
) -> sqlx::Result<Option<(DraftContext, super::assessment::Assessment)>> {
    Ok(assess_with_proof(pool, run, None)
        .await?
        .map(|(draft, result, _)| (draft, result)))
}

async fn prepare_input(
    tx: &mut Transaction<'_, MySql>,
    run: u64,
    input: u64,
) -> sqlx::Result<Option<(String, super::assessment::Prepared)>> {
    let row = sqlx::query(
        "SELECT c.page_id,CAST(m.content->>'$.text' AS CHAR CHARACTER SET utf8mb4) AS question
        FROM messenger_messages m JOIN messenger_conversations c ON c.id=m.conversation_id
        WHERE m.id=? AND JSON_TYPE(m.content->'$.text')='STRING'",
    )
    .bind(input)
    .fetch_optional(tx.as_mut())
    .await?;
    let Some(row) = row else { return Ok(None) };
    let question: String = row.try_get("question")?;
    let prepared =
        super::assessment::prepare(tx, row.try_get("page_id")?, Some(run), &question, "").await?;
    Ok(prepared.map(|p| (question, p)))
}

pub(super) async fn assess_with_proof(
    pool: &MySqlPool,
    run: u64,
    generation: Option<&[u8; 16]>,
) -> sqlx::Result<Option<(DraftContext, super::assessment::Assessment, String)>> {
    let mut tx = pool.begin().await?;
    if let Some(generation) = generation {
        let held: Option<u64> = sqlx::query_scalar(
            "SELECT id FROM worker_leases WHERE run_id=?
            AND kind='slot' AND generation=? AND expires_at>UTC_TIMESTAMP(6) FOR UPDATE",
        )
        .bind(run)
        .bind(generation.as_slice())
        .fetch_optional(tx.as_mut())
        .await?;
        if held.is_none() {
            return Ok(None);
        }
    }
    let Some(draft) = current(&mut tx, run, "running").await? else {
        return Ok(None);
    };
    if !reserve_tool_call(&mut tx, run).await? {
        return Ok(None);
    }
    let prepared = prepare_input(&mut tx, run, draft.latest_input).await?;
    tx.commit().await?;
    let Some((question, prepared)) = prepared else {
        return Ok(None);
    };
    let proof = prepared.fingerprint()?;
    if prepared.inference.is_none() {
        return Ok(Some((draft, prepared.assessment, proof)));
    }
    let outcome = prepared.generate(&question, "").await;
    let mut tx = pool.begin().await?;
    if current(&mut tx, run, "running").await?.as_ref() != Some(&draft) {
        return Ok(None);
    }
    let latest = prepare_input(&mut tx, run, draft.latest_input).await?;
    if latest.as_ref().map(|(_, p)| p) != Some(&prepared) {
        return Ok(None);
    }
    tx.commit().await?;
    Ok(Some((draft, prepared.finish(outcome), proof)))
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
    if draft.policy_mode != "immediate"
        || text.trim().is_empty()
        || current(&mut tx, draft.run, "running").await?.as_ref() != Some(draft)
    {
        tx.rollback().await?;
        return Ok(Dispatch::Blocked);
    }
    send_checked(pool, tx, draft, text, None, send).await
}

async fn send_checked<F, Fut>(
    pool: &MySqlPool,
    mut tx: Transaction<'_, MySql>,
    draft: &DraftContext,
    text: &str,
    step: Option<u64>,
    send: F,
) -> sqlx::Result<Dispatch>
where
    F: FnOnce(Outgoing) -> Fut,
    Fut: Future<Output = Option<Vec<u8>>>,
{
    if !reserve_tool_call(&mut tx, draft.run).await? {
        tx.rollback().await?;
        return Ok(Dispatch::Blocked);
    }
    let id = sqlx::query(
        "INSERT INTO messenger_messages(conversation_id,author,run_id,occurred_at,content,status)
         VALUES(?,'agent',?,UTC_TIMESTAMP(6),JSON_OBJECT('text',?,'reply_to',?,'page',?,'recipient_hex',HEX(?),'step',?),'sending')",
    )
    .bind(draft.conversation)
    .bind(draft.run)
    .bind(text)
    .bind(draft.latest_input)
    .bind(&draft.page).bind(&draft.psid).bind(step)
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
    finish_send(pool, id, draft.run, step, receipt).await
}

pub struct ProviderEvidence {
    pub command: Outgoing,
    pub receipt: Vec<u8>,
}

/// A trusted provider adapter looks up evidence for this exact stored command.
/// A missing receipt keeps the command pending and consumes no further tool calls.
pub async fn recover_reply<F, Fut>(pool: &MySqlPool, id: u64, lookup: F) -> sqlx::Result<Dispatch>
where
    F: FnOnce(Outgoing) -> Fut,
    Fut: Future<Output = Option<ProviderEvidence>>,
{
    let row=sqlx::query("SELECT run_id, CAST(content->>'$.page' AS CHAR CHARACTER SET utf8mb4) AS page,
        UNHEX(JSON_UNQUOTE(content->'$.recipient_hex')) AS psid, CAST(content->>'$.text' AS CHAR CHARACTER SET utf8mb4) AS body,
        CAST(NULLIF(JSON_UNQUOTE(content->'$.step'),'null') AS UNSIGNED) AS step
        FROM messenger_messages WHERE id=? AND author='agent' AND status IN ('sending','reconcile') AND meta_mid IS NULL")
        .bind(id).fetch_optional(pool).await?;
    let Some(row) = row else {
        return Ok(Dispatch::Blocked);
    };
    let (page, psid) = (
        row.try_get::<Option<String>, _>("page")?,
        row.try_get::<Option<Vec<u8>>, _>("psid")?,
    );
    let receipt = if let (Some(page), Some(psid)) = (page, psid) {
        let expected = Outgoing {
            message_id: id,
            page,
            psid,
            text: row.try_get("body")?,
        };
        lookup(expected.clone())
            .await
            .filter(|e| e.command == expected)
            .map(|e| e.receipt)
    } else {
        None
    };
    finish_send(
        pool,
        id,
        row.try_get("run_id")?,
        row.try_get("step")?,
        receipt,
    )
    .await
}

async fn finish_send(
    pool: &MySqlPool,
    id: u64,
    run: u64,
    step: Option<u64>,
    receipt: Option<Vec<u8>>,
) -> sqlx::Result<Dispatch> {
    let mut tx = pool.begin().await?;
    let result = finish_in_tx(&mut tx, id, run, step, receipt).await?;
    tx.commit().await?;
    Ok(result)
}

pub(super) async fn finish_in_tx(
    finish: &mut Transaction<'_, MySql>,
    id: u64,
    run: u64,
    step: Option<u64>,
    receipt: Option<Vec<u8>>,
) -> sqlx::Result<Dispatch> {
    let receipt = receipt.filter(|value| !value.is_empty() && value.len() <= 255);
    let (status, result) = if receipt.is_some() {
        ("accepted", Dispatch::Accepted)
    } else {
        ("reconcile", Dispatch::Reconcile)
    };
    let updated = sqlx::query(
        "UPDATE messenger_messages SET status=?, meta_mid=? WHERE id=? AND status IN ('sending','reconcile') AND meta_mid IS NULL",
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
        return Ok(if confirmed {
            Dispatch::Accepted
        } else {
            Dispatch::Reconcile
        });
    }
    if let Some(step) = step {
        sqlx::query("UPDATE run_steps SET status=? WHERE id=? AND run_id=? AND status IN ('sending','reconcile')")
            .bind(status).bind(step).bind(run).execute(finish.as_mut()).await?;
    }
    if result == Dispatch::Accepted {
        sqlx::query("UPDATE runs SET status='running' WHERE id=? AND status='reconcile' AND NOT EXISTS (SELECT 1 FROM messenger_messages WHERE run_id=? AND status='reconcile') AND NOT EXISTS (SELECT 1 FROM run_steps WHERE run_id=? AND status='reconcile')")
            .bind(run).bind(run).bind(run).execute(finish.as_mut()).await?;
    }
    if result == Dispatch::Reconcile {
        sqlx::query("UPDATE runs SET status='reconcile' WHERE id=? AND status='running'")
            .bind(run)
            .execute(finish.as_mut())
            .await?;
    }
    if result == Dispatch::Accepted {
        let managed:bool=sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM run_steps WHERE run_id=?
            AND action='messenger_draft' AND status='succeeded' AND payload->>'$.source_proof' IS NOT NULL)")
            .bind(run).fetch_one(finish.as_mut()).await?;
        if managed {
            super::executor::finish(finish, run, "succeeded", "messenger_reply_accepted").await?;
        }
    }
    Ok(result)
}
