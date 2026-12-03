use automarketing::messenger::admission::{admit_one, prepare_one};
use hmac::{Hmac, Mac};
use serde_json::json;
use sha2::Sha256;
use sqlx::MySqlPool;
use std::{
    process::{Child, Command},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

struct Worker(Child);
impl Drop for Worker {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[tokio::test]
#[ignore = "requires fresh automarketing_test_* MySQL"]
async fn signed_messages_start_one_run() -> Result<(), Box<dyn std::error::Error>> {
    let url = std::env::var("AUTOMARKETING_MYSQL_TEST_URL")?;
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
    sqlx::raw_sql(include_str!("../docs/schema.mysql.sql"))
        .execute(&db)
        .await?;
    sqlx::raw_sql("INSERT INTO users(email,password_hash,role) VALUES('local','fixture','member'),('owner','fixture','member');
        INSERT INTO pages(owner_id,name,meta_page_id,official_name,token_ref,token_state,capabilities,webhook_state)
        VALUES(2,'A','page-A','A','fixture','valid',JSON_OBJECT('pages_messaging',true),'verified');
        INSERT INTO resource_grants(grantee_id,granted_by,page_id,permission) VALUES(1,2,1,'run');
        INSERT INTO cli_capabilities(cli_name,version,capabilities,enabled) VALUES('fixture','1','{}',1);
        INSERT INTO agents(owner_id,name,root_dir,messenger_page_id) VALUES(2,'A','fixture',1);
        INSERT INTO agent_revisions(agent_id,revision,cli_id,model,manifest) VALUES(1,1,1,'old','{}'),(1,2,1,'new','{}');
        INSERT INTO workflows(creator_id,agent_id,page_id,name,prompt,action,trigger_kind,approval_policy)
        VALUES(1,1,1,'reply','fixture prompt','messenger_reply','message',JSON_OBJECT('mode','immediate'));
        INSERT INTO messenger_routes(page_id,agent_id,workflow_id,version,zalo_bot_ref,zalo_group_ref)
        VALUES(1,1,1,1,'bot','group')").execute(&db).await?;
    // Launch the web executable with fixture secrets isolated to the child.
    use std::io::{BufRead, BufReader};
    let mut server = Worker(
        Command::new(env!("CARGO_BIN_EXE_web"))
            .env("AUTOMARKETING_DATABASE_URL", &url)
            .env("AUTOMARKETING_WEB_PORT", "0")
            .env("AUTOMARKETING_META_APP_SECRET", "fixture")
            .env("AUTOMARKETING_META_APP_ID", "123")
            .stdout(std::process::Stdio::piped())
            .spawn()?,
    );
    let mut line = String::new();
    BufReader::new(server.0.stdout.take().unwrap()).read_line(&mut line)?;
    let addr: std::net::SocketAddr = line.trim().strip_prefix("Listening on ").unwrap().parse()?;
    assert!(addr.ip().is_loopback());
    let endpoint = format!("http://{addr}/webhooks/meta");
    let client = reqwest::Client::new();
    let post = |who: &str, mids: &[&str]| {
        let events: Vec<_> = mids
            .iter()
            .map(|mid| {
                json!({"sender":{"id":who},"recipient":{"id":"page-A"},
            "timestamp":SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis() as u64,
            "message":{"mid":mid,"text":"fixture"}})
            })
            .collect();
        let body =
            json!({"object":"page","entry":[{"id":"page-A","messaging":events}]}).to_string();
        let mut mac = Hmac::<Sha256>::new_from_slice(b"fixture").unwrap();
        mac.update(body.as_bytes());
        client
            .post(&endpoint)
            .header(
                "x-hub-signature-256",
                format!("sha256={}", hex::encode(mac.finalize().into_bytes())),
            )
            .body(body)
            .send()
    };
    let start_worker = || -> std::io::Result<Worker> {
        Ok(Worker(
            Command::new(env!("CARGO_BIN_EXE_worker"))
                .env("AUTOMARKETING_DATABASE_URL", &url)
                .env("AUTOMARKETING_APPROVAL_KEY", "11".repeat(32))
                .env("AUTOMARKETING_PUBLIC_ORIGIN", "http://127.0.0.1")
                .env("AUTOMARKETING_ZALO_MOCK_ORIGIN", "http://127.0.0.1:1")
                .spawn()?,
        ))
    };
    let began = Instant::now();
    post("first", &["a", "b"]).await?.error_for_status()?;
    post("first", &["a", "b"]).await?.error_for_status()?;
    let workers = [start_worker()?, start_worker()?];
    let run: u64 = tokio::time::timeout(Duration::from_secs(12), async {
        loop {
            if let Some(id) = sqlx::query_scalar(
                "SELECT run_id FROM run_steps WHERE action='messenger_draft' AND status='pending'",
            )
            .fetch_optional(&db)
            .await?
            {
                return Ok::<u64, sqlx::Error>(id);
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await??;
    println!("webhook_to_draft_queue_ms={}", began.elapsed().as_millis());
    drop(workers);
    post("first", &["c", "a"]).await?.error_for_status()?;
    let linked: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM messenger_messages m JOIN webhook_events e ON e.id=m.event_id
        WHERE m.run_id=? AND e.status='processed'",
    )
    .bind(run)
    .fetch_one(&db)
    .await?;
    assert_eq!(linked, 3);
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM runs")
            .fetch_one(&db)
            .await?,
        1
    );
    let valid: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM runs r JOIN webhook_events e ON e.id=r.webhook_event_id
        JOIN messenger_conversations c ON c.active_run_id=r.id JOIN run_steps s ON s.run_id=r.id AND s.action='messenger_draft'
        JOIN messenger_messages m ON m.id=CAST(s.payload->>'$.latest_input' AS UNSIGNED)
        WHERE e.event_key='a' AND m.meta_mid='b' AND c.psid='first' AND r.revision_id=2 AND r.model='new'
        AND r.snapshot->>'$.prompt'='fixture prompt' AND r.tool_calls_used=0 AND r.last_seq=2")
        .fetch_one(&db).await?;
    assert_eq!(valid, 1);
    assert!(prepare_one(&db).await?);
    let refreshed: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM run_steps s JOIN messenger_messages m
        ON m.id=CAST(s.payload->>'$.latest_input' AS UNSIGNED) WHERE s.run_id=? AND s.action='messenger_draft'
        AND s.status='pending' AND s.revision=2 AND m.meta_mid='c'").bind(run).fetch_one(&db).await?;
    assert_eq!(refreshed, 1);
    post("first", &["c"]).await?.error_for_status()?;
    assert!(!prepare_one(&db).await?);
    post("second", &["d"]).await?.error_for_status()?;
    sqlx::query("DELETE FROM resource_grants")
        .execute(&db)
        .await?;
    assert!(!admit_one(&db).await?);
    sqlx::query(
        "INSERT INTO resource_grants(grantee_id,granted_by,page_id,permission) VALUES(1,2,1,'run')",
    )
    .execute(&db)
    .await?;
    assert!(admit_one(&db).await?);
    sqlx::query("UPDATE messenger_routes SET version=2")
        .execute(&db)
        .await?;
    assert!(prepare_one(&db).await?);
    let cancelled: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM runs r JOIN webhook_events e ON e.id=r.webhook_event_id
        JOIN messenger_conversations c ON c.psid='second' WHERE e.event_key='d' AND r.status='cancelled' AND c.active_run_id IS NULL")
        .fetch_one(&db).await?;
    assert_eq!(cancelled, 1);
    Ok(())
}
