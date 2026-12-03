use super::*;

#[derive(serde::Serialize, serde::Deserialize)]
struct ApprovedReply {
    draft: DraftContext,
    text: String,
}

/// The notification adapter owns the opaque message reference and the random link secret.
/// Only the digest is persisted in the approvals table.
pub async fn request_approval(
    pool: &MySqlPool,
    draft: &DraftContext,
    text: &str,
    link_secret: &[u8; 32],
    message_ref: &str,
) -> sqlx::Result<Option<u64>> {
    let mut tx = pool.begin().await?;
    if draft.policy_mode != "required"
        || text.trim().is_empty()
        || draft.approver_id.is_none()
        || current(&mut tx, draft.run, "running").await?.as_ref() != Some(draft)
    {
        return Ok(None);
    }
    let payload = serde_json::json!({"draft":draft,"text":text}).to_string();
    // The run is already locked, so two admissions cannot allocate this position.
    let position: u64 = sqlx::query_scalar(
        "SELECT CAST(COALESCE(MAX(position),0)+1 AS UNSIGNED) FROM run_steps WHERE run_id=?",
    )
    .bind(draft.run)
    .fetch_one(tx.as_mut())
    .await?;
    let step = sqlx::query("INSERT INTO run_steps(run_id,position,action,payload,status) VALUES(?,?,'messenger_reply',?,'waiting')")
        .bind(draft.run).bind(position).bind(&payload).execute(tx.as_mut()).await?.last_insert_id();
    let approval = insert_revision(
        &mut tx,
        step,
        1,
        draft.approver_id,
        &payload,
        link_secret,
        message_ref,
    )
    .await?;
    sqlx::query("UPDATE runs SET status='waiting_approval' WHERE id=?")
        .bind(draft.run)
        .execute(tx.as_mut())
        .await?;
    tx.commit().await?;
    Ok(Some(approval))
}

async fn insert_revision(
    tx: &mut Transaction<'_, MySql>,
    step: u64,
    revision: u32,
    approver: Option<u64>,
    payload: &str,
    link_secret: &[u8; 32],
    message_ref: &str,
) -> sqlx::Result<u64> {
    let row = sqlx::query("INSERT INTO approvals(step_id,revision,approver_id,content_snapshot,token_hash,expires_at,status)
        SELECT ?,?,?,?,UNHEX(SHA2(?,256)),TIMESTAMPADD(MINUTE,approval_timeout_minutes,UTC_TIMESTAMP(6)),'pending' FROM settings")
        .bind(step).bind(revision).bind(approver).bind(payload).bind(link_secret.as_slice()).execute(tx.as_mut()).await?;
    if row.rows_affected() != 1 {
        return Err(sqlx::Error::Protocol("missing approval settings".into()));
    }
    let approval = row.last_insert_id();
    sqlx::query("INSERT INTO notification_outbox(approval_id,status,message_ref,next_attempt_at) VALUES(?,'pending',?,UTC_TIMESTAMP(6))")
        .bind(approval).bind(message_ref).execute(tx.as_mut()).await?;
    Ok(approval)
}

/// Worker-side edit of the waiting step. Reissue from current route and latest customer message.
pub async fn revise_reply(
    pool: &MySqlPool,
    prior: u64,
    text: &str,
    link_secret: &[u8; 32],
    message_ref: &str,
) -> sqlx::Result<Option<u64>> {
    let mut tx = pool.begin().await?;
    let Some((original, status, step)) = checked(&mut tx, prior).await? else {
        return Ok(None);
    };
    if !matches!(status.as_str(), "pending" | "approved") || text.trim().is_empty() {
        return Ok(None);
    }
    let draft = original.draft;
    let previous: u32 = sqlx::query_scalar("SELECT revision FROM approvals WHERE id=?")
        .bind(prior)
        .fetch_one(tx.as_mut())
        .await?;
    let revision = previous
        .checked_add(1)
        .ok_or_else(|| sqlx::Error::Protocol("revision overflow".into()))?;
    let payload = serde_json::json!({"draft":draft,"text":text}).to_string();
    sqlx::query("UPDATE approvals SET status='superseded' WHERE id=?")
        .bind(prior)
        .execute(tx.as_mut())
        .await?;
    sqlx::query("UPDATE run_steps SET revision=?,payload=? WHERE id=?")
        .bind(revision)
        .bind(&payload)
        .bind(step)
        .execute(tx.as_mut())
        .await?;
    let id = insert_revision(
        &mut tx,
        step,
        revision,
        draft.approver_id,
        &payload,
        link_secret,
        message_ref,
    )
    .await?;
    tx.commit().await?;
    Ok(Some(id))
}

// Lock the decision, the exact revision, and the approver's current Page grant.
async fn checked(
    tx: &mut Transaction<'_, MySql>,
    approval: u64,
) -> sqlx::Result<Option<(ApprovedReply, String, u64)>> {
    let row=sqlx::query("SELECT CAST(a.content_snapshot AS CHAR CHARACTER SET utf8mb4) AS payload,a.status,s.id,s.run_id FROM approvals a
        JOIN run_steps s ON s.id=a.step_id AND s.revision=a.revision AND s.payload=a.content_snapshot
        JOIN runs r ON r.id=s.run_id AND r.status='waiting_approval'
        JOIN workflows w ON w.id=r.workflow_id AND w.approver_id=a.approver_id
        JOIN pages p ON p.id=w.page_id
        LEFT JOIN resource_grants g ON g.page_id=p.id AND g.grantee_id=a.approver_id AND g.permission='approve'
        WHERE a.id=? AND s.status='waiting' AND s.action='messenger_reply' AND a.expires_at>UTC_TIMESTAMP(6)
        AND (p.owner_id=a.approver_id OR g.id IS NOT NULL) FOR UPDATE")
        .bind(approval).fetch_optional(tx.as_mut()).await?;
    let Some(row) = row else { return Ok(None) };
    let reply: ApprovedReply = serde_json::from_str(row.try_get("payload")?)
        .map_err(|err| sqlx::Error::Decode(Box::new(err)))?;
    if reply.draft.run != row.try_get::<u64, _>("run_id")? {
        return Ok(None);
    }
    if current(tx, reply.draft.run, "waiting_approval")
        .await?
        .as_ref()
        != Some(&reply.draft)
    {
        return Ok(None);
    }
    Ok(Some((reply, row.try_get("status")?, row.try_get("id")?)))
}

/// Actor comes from the authenticated web session. Both decisions use the same
/// credential and current-revision checks, including when acknowledging a retry.
pub async fn approve_reply(
    pool: &MySqlPool,
    approval: u64,
    actor: u64,
    link_secret: &[u8; 32],
) -> sqlx::Result<bool> {
    worker_decision(pool, approval, actor, link_secret, Decision::Approve).await
}

pub async fn reject_reply(
    pool: &MySqlPool,
    approval: u64,
    actor: u64,
    link_secret: &[u8; 32],
) -> sqlx::Result<bool> {
    worker_decision(pool, approval, actor, link_secret, Decision::Reject).await
}

#[derive(Clone, Copy, PartialEq, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Decision {
    Approve,
    Reject,
}

#[derive(PartialEq)]
pub(crate) enum DecisionResult {
    Created,
    Replayed,
    Denied,
    Conflict,
}

async fn worker_decision(
    pool: &MySqlPool,
    approval: u64,
    actor: u64,
    link_secret: &[u8; 32],
    decision: Decision,
) -> sqlx::Result<bool> {
    let mut tx = pool.begin().await?;
    let result = decide(&mut tx, approval, actor, link_secret, None, decision).await?;
    tx.commit().await?;
    Ok(matches!(
        result,
        DecisionResult::Created | DecisionResult::Replayed
    ))
}

pub(crate) async fn decide(
    tx: &mut Transaction<'_, MySql>,
    approval: u64,
    actor: u64,
    link_secret: &[u8; 32],
    revision: Option<u32>,
    decision: Decision,
) -> sqlx::Result<DecisionResult> {
    let row=sqlx::query("SELECT (s.payload=a.content_snapshot) AS same_payload,a.status,a.revision,s.revision AS current_revision,s.id AS step_id,s.status AS step_status,r.id AS run_id,r.status AS run_status FROM approvals a
        JOIN run_steps s ON s.id=a.step_id AND s.action='messenger_reply'
        JOIN runs r ON r.id=s.run_id JOIN workflows w ON w.id=r.workflow_id AND w.approver_id=a.approver_id
        JOIN pages p ON p.id=w.page_id AND p.meta_page_id=a.content_snapshot->>'$.draft.page'
        LEFT JOIN resource_grants g ON g.page_id=p.id AND g.grantee_id=a.approver_id AND g.permission='approve'
        WHERE a.id=? AND a.approver_id=? AND a.token_hash=UNHEX(SHA2(?,256))
        AND (p.owner_id=a.approver_id OR g.id IS NOT NULL) FOR UPDATE")
        .bind(approval).bind(actor).bind(link_secret.as_slice()).fetch_optional(tx.as_mut()).await?;
    let Some(row) = row else {
        return Ok(DecisionResult::Denied);
    };
    let stored: u32 = row.try_get("revision")?;
    if !row.try_get::<bool, _>("same_payload")?
        || revision.is_some_and(|expected| expected != stored)
        || stored != row.try_get::<u32, _>("current_revision")?
    {
        return Ok(DecisionResult::Conflict);
    }

    let target = match decision {
        Decision::Approve => "approved",
        Decision::Reject => "rejected",
    };
    let status: String = row.try_get("status")?;
    if status != "pending" {
        return Ok(if status == target {
            DecisionResult::Replayed
        } else {
            DecisionResult::Conflict
        });
    }
    if row.try_get::<String, _>("step_status")? != "waiting"
        || row.try_get::<String, _>("run_status")? != "waiting_approval"
    {
        return Ok(DecisionResult::Conflict);
    }
    if decision == Decision::Approve && checked(tx, approval).await?.is_none() {
        return Ok(DecisionResult::Conflict);
    }
    let updated = sqlx::query(
        "UPDATE approvals SET status=?,decided_at=UTC_TIMESTAMP(6)
        WHERE id=? AND status='pending' AND expires_at>UTC_TIMESTAMP(6)",
    )
    .bind(target)
    .bind(approval)
    .execute(tx.as_mut())
    .await?
    .rows_affected();
    if updated != 1 {
        return Ok(DecisionResult::Conflict);
    }
    if decision == Decision::Reject {
        end_wait(
            tx,
            row.try_get("run_id")?,
            row.try_get("step_id")?,
            approval,
            "cancelled",
            "approval_rejected",
        )
        .await?;
    }
    Ok(DecisionResult::Created)
}

// Caller holds the current waiting step and run under a row lock.
async fn end_wait(
    tx: &mut Transaction<'_, MySql>,
    run: u64,
    step: u64,
    approval: u64,
    status: &str,
    event: &str,
) -> sqlx::Result<()> {
    sqlx::query("UPDATE run_steps SET status=? WHERE id=?")
        .bind(status)
        .bind(step)
        .execute(tx.as_mut())
        .await?;
    sqlx::query(
        "UPDATE runs SET status=?,finished_at=UTC_TIMESTAMP(6),last_seq=last_seq+1 WHERE id=?",
    )
    .bind(status)
    .bind(run)
    .execute(tx.as_mut())
    .await?;
    sqlx::query(
        "INSERT INTO run_events(run_id,seq,step_id,kind,payload)
        SELECT id,last_seq,?,?,JSON_OBJECT('approval_id',?) FROM runs WHERE id=?",
    )
    .bind(step)
    .bind(event)
    .bind(approval)
    .bind(run)
    .execute(tx.as_mut())
    .await?;
    crate::messenger::executor::requeue_followups(tx, run).await?;
    sqlx::query("UPDATE messenger_conversations SET active_run_id=NULL WHERE active_run_id=?")
        .bind(run)
        .execute(tx.as_mut())
        .await?;
    Ok(())
}

/// Expire one waiting Messenger step. A previous approval remains in the audit
/// trail even if its send window elapsed before the worker resumed.
pub async fn expire_next_reply(pool: &MySqlPool) -> sqlx::Result<Option<u64>> {
    let mut tx = pool.begin().await?;
    let row=sqlx::query("SELECT a.id,s.id AS step_id,r.id AS run_id FROM approvals a
        JOIN run_steps s ON s.id=a.step_id AND s.revision=a.revision AND s.action='messenger_reply' AND s.status='waiting'
        JOIN runs r ON r.id=s.run_id AND r.status='waiting_approval'
        WHERE a.status IN ('pending','approved') AND a.expires_at<=UTC_TIMESTAMP(6)
        ORDER BY a.expires_at,a.id LIMIT 1 FOR UPDATE SKIP LOCKED")
        .fetch_optional(tx.as_mut()).await?;
    let Some(row) = row else { return Ok(None) };
    let approval = row.try_get("id")?;
    sqlx::query("UPDATE approvals SET status='expired' WHERE id=? AND status='pending'")
        .bind(approval)
        .execute(tx.as_mut())
        .await?;
    end_wait(
        &mut tx,
        row.try_get("run_id")?,
        row.try_get("step_id")?,
        approval,
        "expired",
        "approval_expired",
    )
    .await?;
    tx.commit().await?;
    Ok(Some(approval))
}

pub async fn resume_reply<F, Fut>(
    pool: &MySqlPool,
    approval: u64,
    send: F,
) -> sqlx::Result<Dispatch>
where
    F: FnOnce(Outgoing) -> Fut,
    Fut: Future<Output = Option<Vec<u8>>>,
{
    let mut tx = pool.begin().await?;
    let Some((reply, status, step)) = checked(&mut tx, approval).await? else {
        return Ok(Dispatch::Blocked);
    };
    if status != "approved" {
        return Ok(Dispatch::Blocked);
    }
    sqlx::query("UPDATE run_steps SET status='sending' WHERE id=?")
        .bind(step)
        .execute(tx.as_mut())
        .await?;
    sqlx::query("UPDATE runs SET status='running' WHERE id=?")
        .bind(reply.draft.run)
        .execute(tx.as_mut())
        .await?;
    send_checked(pool, tx, &reply.draft, &reply.text, Some(step), send).await
}
