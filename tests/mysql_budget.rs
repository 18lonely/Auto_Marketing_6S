use automarketing::storage::reserve_tool_call;
use sqlx::{Connection, MySqlConnection, MySqlPool};
use std::{env, sync::Arc};
use tokio::{sync::Barrier, task::JoinSet};

const FIXTURE: &str = "
INSERT INTO users(email,password_hash,role) VALUES('fixture@example.invalid','fixture','member');
INSERT INTO cli_capabilities(cli_name,version,capabilities) VALUES('fixture','1','{}');
INSERT INTO agents(owner_id,name,root_dir) VALUES(1,'fixture','fixture');
INSERT INTO agent_revisions(agent_id,revision,cli_id,model,manifest) VALUES(1,1,1,'fixture','{}');
INSERT INTO workflows(creator_id,agent_id,name,prompt,trigger_kind,approval_policy)
    VALUES(1,1,'fixture','fixture','manual','{}');
INSERT INTO runs(workflow_id,initiator_id,agent_id,revision_id,cli_version,model,
    trigger_kind,request_key,snapshot,status,tool_call_limit)
    VALUES(1,1,1,1,'1','fixture','manual',UUID_TO_BIN(UUID()),'{}','running',2);";

#[tokio::test]
#[ignore = "requires AUTOMARKETING_MYSQL_TEST_URL pointing to a fresh automarketing_test_* database"]
async fn committed_budget_survives_worker_reconnect_and_contended_last_slot() -> sqlx::Result<()> {
    let url = env::var("AUTOMARKETING_MYSQL_TEST_URL").expect("missing test database URL");
    let mut worker = MySqlConnection::connect(&url).await?;
    let name: String = sqlx::query_scalar("SELECT DATABASE()")
        .fetch_one(&mut worker)
        .await?;
    assert!(
        name.starts_with("automarketing_test_"),
        "expected a dedicated test database"
    );
    let tables: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM information_schema.tables WHERE table_schema=DATABASE()",
    )
    .fetch_one(&mut worker)
    .await?;
    assert_eq!(tables, 0, "test requires an empty database");
    sqlx::raw_sql(include_str!("../docs/schema.mysql.sql"))
        .execute(&mut worker)
        .await?;
    sqlx::raw_sql(FIXTURE).execute(&mut worker).await?;

    let mut tx = worker.begin().await?;
    assert!(reserve_tool_call(&mut tx, 1).await?);
    tx.rollback().await?;
    let mut tx = worker.begin().await?;
    assert!(reserve_tool_call(&mut tx, 1).await?);
    tx.commit().await?;
    worker.close().await?;

    let pool = MySqlPool::connect(&url).await?;
    let used: u32 = sqlx::query_scalar("SELECT tool_calls_used FROM runs WHERE id=1")
        .fetch_one(&pool)
        .await?;
    assert_eq!(used, 1);
    // Acquire a separate database connection for each contender before releasing them together.
    let gate = Arc::new(Barrier::new(4));
    let mut tasks = JoinSet::new();
    for _ in 0..4 {
        let mut tx = pool.begin().await?;
        let gate = Arc::clone(&gate);
        tasks.spawn(async move {
            gate.wait().await;
            let admitted = reserve_tool_call(&mut tx, 1).await?;
            tx.commit().await?;
            Ok::<_, sqlx::Error>(admitted)
        });
    }
    let mut admitted = 0;
    while let Some(task) = tasks.join_next().await {
        admitted += u32::from(task.unwrap()?);
    }
    assert_eq!(admitted, 1);
    let stored: u32 = sqlx::query_scalar("SELECT tool_calls_used FROM runs WHERE id=1")
        .fetch_one(&pool)
        .await?;
    assert_eq!(stored, 2);
    sqlx::query("INSERT INTO runs(workflow_id,initiator_id,agent_id,revision_id,cli_version,model,trigger_kind,request_key,snapshot,status,tool_call_limit)
                 VALUES(1,1,1,1,'1','fixture','manual',UUID_TO_BIN(UUID()),'{}','cancelled',2)")
        .execute(&pool).await?;
    let mut tx = pool.begin().await?;
    assert!(!reserve_tool_call(&mut tx, 2).await?);
    assert!(!reserve_tool_call(&mut tx, 0).await?);
    tx.commit().await?;
    let cancelled_used: u32 = sqlx::query_scalar("SELECT tool_calls_used FROM runs WHERE id=2")
        .fetch_one(&pool)
        .await?;
    assert_eq!(cancelled_used, 0);
    Ok(())
}
