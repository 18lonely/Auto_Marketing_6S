use argon2::{Argon2, PasswordHasher, password_hash::SaltString};
use automarketing::{
    messenger::dispatch::{Dispatch, begin_draft, resume_reply},
    zalo::LinkKey,
};
use sqlx::MySqlPool;
use std::process::Command;

#[tokio::test]
#[ignore = "requires fresh MySQL fixture, built frontend, Chromium and OpenSSL"]
async fn notify_review_and_dispatch() -> sqlx::Result<()> {
    let url = std::env::var("AUTOMARKETING_MYSQL_TEST_URL").unwrap();
    let db = MySqlPool::connect(&url).await?;
    let name: String = sqlx::query_scalar("SELECT DATABASE()")
        .fetch_one(&db)
        .await?;
    assert!(name.starts_with("automarketing_test_"));
    let count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM information_schema.tables WHERE table_schema=DATABASE()",
    )
    .fetch_one(&db)
    .await?;
    assert_eq!(count, 0);
    for script in [include_str!("../docs/schema.mysql.sql"),include_str!("fixtures/budget.sql"),include_str!("fixtures/messenger_send.sql"),
        "UPDATE workflows SET approver_id=2,approval_policy=JSON_OBJECT('mode','required');
         UPDATE runs SET snapshot=JSON_OBJECT('approval_policy',JSON_OBJECT('mode','required'),'approver_id',2);
         INSERT INTO webhook_events(page_id,event_key,topic,payload,status) VALUES(1,'event-2','message','{}','processed');
         INSERT INTO runs(workflow_id,initiator_id,agent_id,revision_id,cli_version,model,trigger_kind,webhook_event_id,snapshot,status,tool_call_limit)
           SELECT workflow_id,initiator_id,agent_id,revision_id,cli_version,model,trigger_kind,2,snapshot,'running',2 FROM runs WHERE id=1;
         INSERT INTO messenger_conversations(page_id,psid,active_run_id) VALUES(1,'recipient-B',2);
         INSERT INTO messenger_messages(conversation_id,event_id,author,run_id,occurred_at,content,status)
           VALUES(2,2,'customer',2,UTC_TIMESTAMP(6),'{}','received');"]{
        sqlx::raw_sql(script).execute(&db).await?;
    }
    let hash = Argon2::default()
        .hash_password(
            b"approval-test-password",
            &SaltString::generate(&mut rand::rngs::OsRng),
        )
        .unwrap()
        .to_string();
    sqlx::query("UPDATE users SET password_hash=?,zalo_chat_ref='fixture-reviewer' WHERE id=2")
        .bind(hash)
        .execute(&db)
        .await?;
    let key_hex = hex::encode(rand::random::<[u8; 32]>());
    let key = LinkKey::from_hex(&key_hex).unwrap();
    let old = key
        .request(&db, &begin_draft(&db, 1).await?.unwrap(), "Old draft")
        .await?
        .unwrap();
    let a = key
        .revise(&db, old, "Dạ, hộp trà sen có giá 85.000 đồng.")
        .await?
        .unwrap();
    let b = key
        .request(&db, &begin_draft(&db, 2).await?.unwrap(), "Tin cần từ chối")
        .await?
        .unwrap();
    let browser = Command::new("node")
        .arg(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/frontend/tests/approval.mjs"
        ))
        .args([env!("CARGO_BIN_EXE_web"), env!("CARGO_BIN_EXE_worker")])
        .arg(a.to_string())
        .arg(b.to_string())
        .env("AUTOMARKETING_APPROVAL_KEY", key_hex)
        .env("AUTOMARKETING_DATABASE_URL", url)
        .status()
        .unwrap();
    assert!(browser.success());
    let attempts: Vec<(u64, u32, String)> = sqlx::query_as(
        "SELECT approval_id,attempts,status FROM notification_outbox ORDER BY approval_id",
    )
    .fetch_all(&db)
    .await?;
    assert_eq!(
        attempts,
        vec![
            (old, 0, "pending".into()),
            (a, 2, "sent".into()),
            (b, 1, "sent".into())
        ]
    );
    assert_eq!(
        resume_reply(&db, b, |_| async { panic!("unexpected send") }).await?,
        Dispatch::Blocked
    );
    assert_eq!(
        resume_reply(&db, a, |m| async move {
            assert_eq!(m.page, "page-A");
            assert_eq!(m.psid, b"recipient-A");
            assert_eq!(m.text, "Dạ, hộp trà sen có giá 85.000 đồng.");
            Some(b"fixture-mid".to_vec())
        })
        .await?,
        Dispatch::Accepted
    );
    assert_eq!(
        resume_reply(&db, a, |_| async { panic!("duplicate") }).await?,
        Dispatch::Blocked
    );
    Ok(())
}
