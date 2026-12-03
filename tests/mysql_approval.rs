use automarketing::messenger::dispatch::*;
use sqlx::MySqlPool;
use std::{fs, process::Command};

async fn pool() -> sqlx::Result<MySqlPool> {
    MySqlPool::connect(&std::env::var("AUTOMARKETING_MYSQL_TEST_URL").unwrap()).await
}

fn no_send(_: Outgoing) -> std::future::Ready<Option<Vec<u8>>> {
    panic!("unexpected external send")
}

#[tokio::test]
#[ignore = "subprocess launched by approval recovery test"]
async fn interrupted_worker() {
    let Ok(path) = std::env::var("AM_TEST_RECEIVER") else {
        return;
    };
    resume_reply(
        &pool().await.unwrap(),
        std::env::var("AM_TEST_APPROVAL").unwrap().parse().unwrap(),
        |command| async move {
            use std::io::Write;
            let mut log = fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(path)
                .unwrap();
            writeln!(log, "{}", serde_json::to_string(&command).unwrap()).unwrap();
            log.sync_all().unwrap();
            std::process::exit(77);
        },
    )
    .await
    .unwrap();
    panic!("worker did not send");
}

#[tokio::test]
#[ignore = "requires a fresh automarketing_test_* database"]
async fn approval_and_crash_recovery() -> sqlx::Result<()> {
    let pool = pool().await?;
    let db: String = sqlx::query_scalar("SELECT DATABASE()")
        .fetch_one(&pool)
        .await?;
    assert!(db.starts_with("automarketing_test_"));
    let tables: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM information_schema.tables WHERE table_schema=DATABASE()",
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(tables, 0);
    for sql in [include_str!("../docs/schema.mysql.sql"),include_str!("fixtures/budget.sql"),include_str!("fixtures/messenger_send.sql"),
        "UPDATE workflows SET approver_id=2,approval_policy=JSON_OBJECT('mode','required');
         UPDATE runs SET snapshot=JSON_OBJECT('approval_policy',JSON_OBJECT('mode','required'),'approver_id',2);"] {
        sqlx::raw_sql(sql).execute(&pool).await?;
    }
    let draft = begin_draft(&pool, 1).await?.unwrap();
    assert_eq!(
        dispatch_reply(&pool, &draft, "reply", no_send).await?,
        Dispatch::Blocked
    );
    let id = request_approval(&pool, &draft, "reply", &[1; 32], "fixture-zalo-link")
        .await?
        .unwrap();
    assert_eq!(id, 1);
    assert_eq!(resume_reply(&pool, id, no_send).await?, Dispatch::Blocked);
    assert!(!approve_reply(&pool, id, 1, &[1; 32]).await?);
    assert!(!approve_reply(&pool, id, 2, &[2; 32]).await?);
    for _ in 0..2 {
        assert!(approve_reply(&pool, id, 2, &[1; 32]).await?);
    }
    for (change, restore) in [
        (
            "DELETE FROM resource_grants WHERE permission='run'",
            "INSERT INTO resource_grants(grantee_id,granted_by,page_id,permission) VALUES(1,2,1,'run')",
        ),
        (
            "UPDATE run_steps SET revision=2",
            "UPDATE run_steps SET revision=1",
        ),
        (
            "UPDATE run_steps SET payload=JSON_SET(payload,'$.text','edited')",
            "UPDATE run_steps s JOIN approvals a ON a.step_id=s.id SET s.payload=a.content_snapshot",
        ),
        (
            "UPDATE approvals SET expires_at=UTC_TIMESTAMP(6)",
            "UPDATE approvals SET expires_at=UTC_TIMESTAMP(6)+INTERVAL 1 HOUR",
        ),
    ] {
        sqlx::query(change).execute(&pool).await?;
        assert_eq!(resume_reply(&pool, id, no_send).await?, Dispatch::Blocked);
        sqlx::query(restore).execute(&pool).await?;
    }
    let replacement = revise_reply(
        &pool,
        id,
        "edited reply",
        &[3; 32],
        "fixture-zalo-revision-2",
    )
    .await?
    .unwrap();
    assert_eq!(resume_reply(&pool, id, no_send).await?, Dispatch::Blocked);
    assert!(!approve_reply(&pool, replacement, 2, &[1; 32]).await?);
    assert!(approve_reply(&pool, replacement, 2, &[3; 32]).await?);
    let id = replacement;
    let temp = tempfile::tempdir().unwrap();
    let log = temp.path().join("provider.jsonl");
    let status = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "interrupted_worker", "--ignored"])
        .env("AM_TEST_RECEIVER", &log)
        .env("AM_TEST_APPROVAL", id.to_string())
        .status()
        .unwrap();
    assert_eq!(status.code(), Some(77));
    let observed = fs::read_to_string(&log).unwrap();
    assert_eq!(observed.lines().count(), 1);
    let observed: Outgoing = serde_json::from_str(observed.trim()).unwrap();
    assert_eq!(
        (
            &observed.page[..],
            observed.psid.as_slice(),
            &observed.text[..]
        ),
        ("page-A", b"recipient-A".as_slice(), "edited reply")
    );
    let message = observed.message_id;
    recover_after_lease(&pool, message).await?;
    let mut other = observed.clone();
    other.psid = b"other".to_vec();
    assert_eq!(
        recover_reply(&pool, message, |_| async move {
            Some(ProviderEvidence {
                command: other,
                receipt: b"other-message".to_vec(),
            })
        })
        .await?,
        Dispatch::Reconcile
    );
    assert_eq!(
        recover_reply(&pool, message, |_| async { None }).await?,
        Dispatch::Reconcile
    );
    assert_eq!(resume_reply(&pool, id, no_send).await?, Dispatch::Blocked);
    let log_path = log.clone();
    let response = tokio::task::spawn_blocking(move || {
        Command::new("node")
            .arg(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/tests/meta_callback.mjs"
            ))
            .arg(env!("CARGO_BIN_EXE_web"))
            .arg(log_path)
            .env(
                "AUTOMARKETING_DATABASE_URL",
                std::env::var("AUTOMARKETING_MYSQL_TEST_URL").unwrap(),
            )
            .status()
            .unwrap()
    })
    .await
    .unwrap();
    assert!(response.success());
    let unresolved:i64=sqlx::query_scalar("SELECT COUNT(*) FROM webhook_events WHERE payload->>'$.kind'='messenger_echo' AND status='pending'")
        .fetch_one(&pool).await?;
    assert_eq!(unresolved, 3);
    let customers:i64=sqlx::query_scalar("SELECT COUNT(*) FROM messenger_messages WHERE meta_mid='inbound-duplicate' AND author='customer'").fetch_one(&pool).await?;
    assert_eq!(customers, 1);
    assert_eq!(fs::read_to_string(&log).unwrap().lines().count(), 1);
    let state:(String,String,u32)=sqlx::query_as("SELECT s.status,m.status,r.tool_calls_used FROM run_steps s JOIN runs r ON r.id=s.run_id JOIN messenger_messages m ON m.run_id=r.id WHERE m.meta_mid='receipt-after-restart'").fetch_one(&pool).await?;
    assert_eq!(state, ("accepted".into(), "accepted".into(), 1));
    // Receipts arrived before the matching echo. Only the right Page/PSID
    // and the echo's provider clock can establish delivery and read status.
    use automarketing::messenger::receipts::{reconcile_one, record};
    let message_status = || {
        sqlx::query_scalar::<_, String>("SELECT status FROM messenger_messages WHERE id=?")
            .bind(message)
            .fetch_one(&pool)
    };
    assert!(reconcile_one(&pool).await?);
    assert_eq!(message_status().await?, "delivered");
    assert!(reconcile_one(&pool).await?);
    assert_eq!(message_status().await?, "read");
    assert!(!reconcile_one(&pool).await?);
    let totals:(i64,i64)=sqlx::query_as("SELECT COUNT(*),COUNT(CASE WHEN status='processed' THEN 1 END) FROM webhook_events WHERE topic IN ('delivery','read')").fetch_one(&pool).await?;
    assert_eq!(totals, (6, 2));
    let psid:Vec<u8>=sqlx::query_scalar("SELECT c.psid FROM messenger_conversations c JOIN messenger_messages m ON m.conversation_id=c.id WHERE m.id=?").bind(message).fetch_one(&pool).await?;
    record(
        &pool,
        "page-A",
        std::str::from_utf8(&psid).unwrap(),
        "delivery",
        &[],
        Some(1700000000100),
    )
    .await?;
    assert!(reconcile_one(&pool).await?);
    assert_eq!(message_status().await?, "read");
    assert!(!reconcile_one(&pool).await?);
    assert_eq!(resume_reply(&pool, id, no_send).await?, Dispatch::Blocked);
    for case in ["reject", "expire-pending", "expire-approved"] {
        terminal_case(&pool, case).await?;
    }
    let (held, _, _, key) = waiting_case(&pool, "echo-hold").await?;
    assert!(approve_reply(&pool, held, 2, &key).await?);
    automarketing::messenger::recovery::record_echo(
        &pool,
        automarketing::messenger::recovery::Echo {
            page: "page-A",
            recipient: "echo-hold",
            text: Some("staff or another app"),
            command: None,
            mid: "unclassified",
        },
    )
    .await?;
    assert_eq!(resume_reply(&pool, held, no_send).await?, Dispatch::Blocked);
    scheduler_restarts(&pool).await?;
    http_decisions(&pool).await?;
    Ok(())
}

async fn waiting_case(db: &MySqlPool, case: &str) -> sqlx::Result<(u64, u64, u64, [u8; 32])> {
    let mut tx = db.begin().await?;
    let event=sqlx::query("INSERT INTO webhook_events(page_id,event_key,topic,payload,status) VALUES(1,?,'message','{}','processed')")
        .bind(case).execute(tx.as_mut()).await?.last_insert_id();
    let run=sqlx::query("INSERT INTO runs(workflow_id,initiator_id,agent_id,revision_id,cli_version,model,trigger_kind,webhook_event_id,snapshot,status,tool_call_limit)
        SELECT workflow_id,initiator_id,agent_id,revision_id,cli_version,model,trigger_kind,?,snapshot,'running',2 FROM runs WHERE id=1")
        .bind(event).execute(tx.as_mut()).await?.last_insert_id();
    let conversation = sqlx::query(
        "INSERT INTO messenger_conversations(page_id,psid,active_run_id) VALUES(1,?,?)",
    )
    .bind(case)
    .bind(run)
    .execute(tx.as_mut())
    .await?
    .last_insert_id();
    sqlx::query("INSERT INTO messenger_messages(conversation_id,event_id,author,run_id,occurred_at,content,status)
        VALUES(?,?,'customer',?,UTC_TIMESTAMP(6),'{}','received')").bind(conversation).bind(event).bind(run).execute(tx.as_mut()).await?;
    tx.commit().await?;
    let draft = begin_draft(db, run).await?.unwrap();
    let secret = [run as u8 + 10; 32];
    let id = request_approval(db, &draft, "pending reply", &secret, case)
        .await?
        .unwrap();
    Ok((id, run, conversation, secret))
}

async fn terminal_case(db: &MySqlPool, case: &str) -> sqlx::Result<()> {
    let (id, run, conversation, secret) = waiting_case(db, case).await?;
    assert_eq!(expire_next_reply(db).await?, None);
    let (decision, terminal) = if case == "reject" {
        // A handoff blocks sending; the authorized reviewer may still close the waiting step.
        sqlx::query(
            "UPDATE messenger_conversations SET mode='handoff',version=version+1 WHERE id=?",
        )
        .bind(conversation)
        .execute(db)
        .await?;
        assert!(!reject_reply(db, id, 1, &secret).await?);
        assert!(!reject_reply(db, id, 2, &[0; 32]).await?);
        let (a, b) = tokio::join!(
            reject_reply(db, id, 2, &secret),
            reject_reply(db, id, 2, &secret)
        );
        assert!(a? && b?);
        assert!(!approve_reply(db, id, 2, &secret).await?);
        ("rejected", "cancelled")
    } else {
        if case == "expire-approved" {
            assert!(approve_reply(db, id, 2, &secret).await?);
            assert!(!reject_reply(db, id, 2, &secret).await?);
        }
        sqlx::query("UPDATE approvals SET expires_at=UTC_TIMESTAMP(6) WHERE id=?")
            .bind(id)
            .execute(db)
            .await?;
        let (a, b) = tokio::join!(expire_next_reply(db), expire_next_reply(db));
        assert!(matches!((a?,b?),(Some(x),None)|(None,Some(x)) if x==id));
        (
            if case == "expire-approved" {
                "approved"
            } else {
                "expired"
            },
            "expired",
        )
    };
    let restarted = pool().await?;
    assert_eq!(
        resume_reply(&restarted, id, no_send).await?,
        Dispatch::Blocked
    );
    assert_eq!(expire_next_reply(&restarted).await?, None);
    let state: (String, String, String, Option<u64>, u32, i64, bool) = sqlx::query_as(
        "SELECT a.status,s.status,r.status,c.active_run_id,r.tool_calls_used,
        (SELECT COUNT(*) FROM run_events e WHERE e.run_id=r.id), r.finished_at IS NOT NULL
        FROM approvals a JOIN run_steps s ON s.id=a.step_id JOIN runs r ON r.id=s.run_id
        JOIN messenger_conversations c ON c.id=? WHERE a.id=?",
    )
    .bind(conversation)
    .bind(id)
    .fetch_one(&restarted)
    .await?;
    assert_eq!(
        state,
        (
            decision.into(),
            terminal.into(),
            terminal.into(),
            None,
            0,
            1,
            true
        )
    );
    let outgoing: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM messenger_messages WHERE run_id=? AND author='agent'",
    )
    .bind(run)
    .fetch_one(&restarted)
    .await?;
    assert_eq!(outgoing, 0);
    Ok(())
}

// Kill and reap only the child started by this fixture, including on assertion failure.
struct ChildProcess(std::process::Child);

impl ChildProcess {
    fn scheduler() -> Self {
        Self(
            Command::new(env!("CARGO_BIN_EXE_scheduler"))
                .env(
                    "AUTOMARKETING_DATABASE_URL",
                    std::env::var("AUTOMARKETING_MYSQL_TEST_URL").unwrap(),
                )
                .spawn()
                .unwrap(),
        )
    }
}

impl Drop for ChildProcess {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

async fn make_due(db: &MySqlPool, id: u64) -> sqlx::Result<()> {
    sqlx::query("UPDATE approvals SET expires_at=UTC_TIMESTAMP(6) WHERE id=?")
        .bind(id)
        .execute(db)
        .await?;
    Ok(())
}

async fn wait_for_expiry(db: &MySqlPool, id: u64, run: u64) -> sqlx::Result<()> {
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(20);
    loop {
        let status: String = sqlx::query_scalar("SELECT status FROM approvals WHERE id=?")
            .bind(id)
            .fetch_one(db)
            .await?;
        if status == "expired" {
            break;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "scheduler did not expire approval {id}"
        );
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    let result: (String, u32, i64, i64) = sqlx::query_as(
        "SELECT status,tool_calls_used,
        (SELECT COUNT(*) FROM run_events WHERE run_id=r.id AND kind='approval_expired'),
        (SELECT COUNT(*) FROM messenger_messages WHERE run_id=r.id AND author='agent')
        FROM runs r WHERE id=?",
    )
    .bind(run)
    .fetch_one(db)
    .await?;
    assert_eq!(result, ("expired".into(), 0, 1, 0));
    Ok(())
}

async fn scheduler_restarts(db: &MySqlPool) -> sqlx::Result<()> {
    let (a, run_a, _, _) = waiting_case(db, "scheduler-a").await?;
    let (b, run_b, _, _) = waiting_case(db, "scheduler-b").await?;
    make_due(db, a).await?;
    let first = ChildProcess::scheduler();
    let mut second = ChildProcess::scheduler();
    wait_for_expiry(db, a, run_a).await?;
    let still_pending: String = sqlx::query_scalar("SELECT status FROM approvals WHERE id=?")
        .bind(b)
        .fetch_one(db)
        .await?;
    assert_eq!(still_pending, "pending");
    drop(first);
    make_due(db, b).await?;
    wait_for_expiry(db, b, run_b).await?;
    assert!(second.0.try_wait().unwrap().is_none());
    drop(second);

    let (c, run_c, _, _) = waiting_case(db, "scheduler-restart").await?;
    make_due(db, c).await?;
    let _restarted = ChildProcess::scheduler();
    wait_for_expiry(db, c, run_c).await
}

async fn http_decisions(db: &MySqlPool) -> sqlx::Result<()> {
    use argon2::{Argon2, PasswordHasher, password_hash::SaltString};
    let salt = SaltString::generate(&mut rand::rngs::OsRng);
    let hash = Argon2::default()
        .hash_password(b"approval-test-password", &salt)
        .unwrap()
        .to_string();
    sqlx::query("UPDATE users SET password_hash=? WHERE id IN (1,2)")
        .bind(hash)
        .execute(db)
        .await?;
    let (approve, run, _, a) = waiting_case(db, "http-approved").await?;
    let (reject, _, _, b) = waiting_case(db, "http-rejected").await?;
    let (expired, _, _, c) = waiting_case(db, "http-expired").await?;
    make_due(db, expired).await?;
    let result = Command::new("node")
        .arg(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/web_approval.mjs"
        ))
        .arg(env!("CARGO_BIN_EXE_web"))
        .arg(approve.to_string())
        .arg(hex::encode(a))
        .arg(reject.to_string())
        .arg(hex::encode(b))
        .arg(expired.to_string())
        .arg(hex::encode(c))
        .env(
            "AUTOMARKETING_DATABASE_URL",
            std::env::var("AUTOMARKETING_MYSQL_TEST_URL").unwrap(),
        )
        .status()
        .unwrap();
    assert!(result.success());
    let (received, age_ms): (i64, i64) = sqlx::query_as("SELECT COUNT(*),
        CAST(COALESCE(TIMESTAMPDIFF(MICROSECOND, MIN(received_at),UTC_TIMESTAMP(6)) DIV 1000,0) AS SIGNED)
        FROM webhook_events WHERE event_key LIKE 'load-%' AND status='pending'")
        .fetch_one(db).await?;
    assert_eq!(received, 50);
    println!("pending_events={received} oldest_pending_ms={age_ms}");
    let sends: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM messenger_messages WHERE run_id=? AND author='agent'",
    )
    .bind(run)
    .fetch_one(db)
    .await?;
    assert_eq!(sends, 0);
    assert_eq!(resume_reply(db, reject, no_send).await?, Dispatch::Blocked);
    assert_eq!(
        resume_reply(db, approve, |msg| async move {
            assert_eq!(msg.text, "pending reply");
            assert_eq!(msg.psid, b"http-approved");
            Some(b"http-ok".to_vec())
        })
        .await?,
        Dispatch::Accepted
    );
    Ok(())
}

async fn recover_after_lease(db: &MySqlPool, message: u64) -> sqlx::Result<()> {
    use automarketing::messenger::recovery::flag_abandoned_send;
    assert!(!flag_abandoned_send(db).await?);
    sqlx::query(
        "UPDATE messenger_messages SET occurred_at=UTC_TIMESTAMP(6)-INTERVAL 1 MINUTE WHERE id=?",
    )
    .bind(message)
    .execute(db)
    .await?;
    sqlx::query("INSERT INTO worker_leases(run_id,kind,holder,generation,process_info,expires_at)
        VALUES(1,'slot','fixture',UUID_TO_BIN(UUID()),JSON_OBJECT(),UTC_TIMESTAMP(6)+INTERVAL 1 MINUTE)").execute(db).await?;
    assert!(!flag_abandoned_send(db).await?);
    sqlx::query("UPDATE worker_leases SET expires_at=UTC_TIMESTAMP(6) WHERE run_id=1")
        .execute(db)
        .await?;
    let start = || {
        ChildProcess(
            Command::new(env!("CARGO_BIN_EXE_worker"))
                .arg("--recovery-only")
                .env(
                    "AUTOMARKETING_DATABASE_URL",
                    std::env::var("AUTOMARKETING_MYSQL_TEST_URL").unwrap(),
                )
                .spawn()
                .unwrap(),
        )
    };
    let _a = start();
    let _b = start();
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(10);
    loop {
        let state:(String,String,String,u32)=sqlx::query_as("SELECT m.status,r.status,s.status,r.tool_calls_used
            FROM messenger_messages m JOIN runs r ON r.id=m.run_id JOIN run_steps s ON s.run_id=r.id WHERE m.id=?")
            .bind(message).fetch_one(db).await?;
        if state.0 == "reconcile" {
            assert_eq!(
                state,
                (
                    "reconcile".into(),
                    "reconcile".into(),
                    "reconcile".into(),
                    1
                )
            );
            break;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "worker did not detect the orphan"
        );
        tokio::time::sleep(std::time::Duration::from_millis(40)).await;
    }
    let events:i64=sqlx::query_scalar("SELECT COUNT(*) FROM run_events WHERE run_id=1 AND kind='messenger_send_interrupted' AND payload->>'$.message_id'=?")
        .bind(message.to_string()).fetch_one(db).await?;
    assert_eq!(events, 1);
    Ok(())
}
