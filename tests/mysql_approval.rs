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
    let observed = fs::read_to_string(log).unwrap();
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
    assert_eq!(
        recover_reply(&pool, message, |command| async move {
            {
                assert_eq!(command, observed);
                Some(ProviderEvidence {
                    command: observed,
                    receipt: b"receipt-after-restart".to_vec(),
                })
            }
        })
        .await?,
        Dispatch::Accepted
    );
    let state:(String,String,u32)=sqlx::query_as("SELECT s.status,m.status,r.tool_calls_used FROM run_steps s JOIN runs r ON r.id=s.run_id JOIN messenger_messages m ON m.run_id=r.id WHERE m.meta_mid='receipt-after-restart'").fetch_one(&pool).await?;
    assert_eq!(state, ("accepted".into(), "accepted".into(), 1));
    assert_eq!(resume_reply(&pool, id, no_send).await?, Dispatch::Blocked);
    Ok(())
}
