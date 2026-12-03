use hmac::{Hmac, Mac};
use serde_json::json;
use sha2::Sha256;
use sqlx::MySqlPool;
use std::{
    io::{BufRead, BufReader},
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

#[path = "common/messenger.rs"]
mod common;

// Keep test processes scoped even when a database or HTTP assertion fails.
struct Service(Child);

impl Drop for Service {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

const RECEIPTS: u32 = 64;
const SECRET: &str = "local-worker-benchmark";

async fn measure(
    db: &MySqlPool,
    client: &reqwest::Client,
    endpoint: &str,
    url: &str,
    workers: usize,
    round: usize,
) -> Result<(), Box<dyn std::error::Error>> {
    let psid = format!("receipt-{round}-{workers}");
    let conversation = sqlx::query("INSERT INTO messenger_conversations(page_id,psid) VALUES(1,?)")
        .bind(&psid)
        .execute(db)
        .await?
        .last_insert_id();
    let mut events = Vec::new();
    for n in 0..RECEIPTS {
        let mid = format!("{psid}-{n}");
        sqlx::query("INSERT INTO messenger_messages(conversation_id,meta_mid,author,occurred_at,content,status)
            VALUES(?,?,'agent',UTC_TIMESTAMP(6),'{}','accepted')")
            .bind(conversation).bind(&mid).execute(db).await?;
        events.push(
            json!({"sender":{"id":psid},"recipient":{"id":"page-A"},"delivery":{"mids":[mid]}}),
        );
    }
    let new_psid = format!("new-{psid}");
    events.push(
        json!({"sender":{"id":new_psid},"recipient":{"id":"page-A"},"timestamp":1700000000000i64,
        "message":{"mid":new_psid,"text":"fixture"}}),
    );
    let body = json!({"object":"page","entry":[{"id":"page-A","messaging":events}]}).to_string();
    let mut mac = Hmac::<Sha256>::new_from_slice(SECRET.as_bytes())?;
    mac.update(body.as_bytes());
    let signature = format!("sha256={}", hex::encode(mac.finalize().into_bytes()));
    // Queue a reproducible burst and its replay before starting the workers.
    for _ in 0..2 {
        client
            .post(endpoint)
            .header("x-hub-signature-256", &signature)
            .body(body.clone())
            .send()
            .await?
            .error_for_status()?;
    }
    let started = Instant::now();
    let mut services = Vec::new();
    for _ in 0..workers {
        services.push(Service(
            Command::new(env!("CARGO_BIN_EXE_worker"))
                .arg("--recovery-only")
                .env("AUTOMARKETING_DATABASE_URL", url)
                .spawn()?,
        ));
    }
    let mut observed = std::collections::HashMap::new();
    loop {
        let done: Vec<(u64, i64)> = sqlx::query_as(
            "SELECT id,TIMESTAMPDIFF(MICROSECOND,received_at,UTC_TIMESTAMP(6))
             FROM webhook_events WHERE topic='delivery' AND status='processed' AND BINARY payload->>'$.psid'=?",
        )
        .bind(&psid)
        .fetch_all(db)
        .await?;
        for (id, latency) in done {
            observed.entry(id).or_insert(latency);
        }
        if observed.len() == RECEIPTS as usize {
            break;
        }
        assert!(
            started.elapsed() < Duration::from_secs(30),
            "timed out with {} receipts completed",
            observed.len()
        );
        for service in &mut services {
            assert!(service.0.try_wait()?.is_none(), "worker exited early");
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    let drain = started.elapsed();
    drop(services);
    let mut samples: Vec<_> = observed.into_values().collect();
    samples.sort_unstable();
    let matched: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM messenger_messages m JOIN webhook_events e
        ON e.id=CAST(m.content->>'$.delivery_event' AS UNSIGNED)
        WHERE m.conversation_id=? AND m.status='delivered' AND e.status='processed'
        AND BINARY e.payload->>'$.mid'=m.meta_mid AND BINARY e.payload->>'$.psid'=?",
    )
    .bind(conversation)
    .bind(&psid)
    .fetch_one(db)
    .await?;
    assert_eq!(matched, i64::from(RECEIPTS));
    let pending: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM messenger_messages m JOIN webhook_events e ON e.id=m.event_id
        WHERE e.event_key=? AND e.status='pending' AND m.run_id IS NULL",
    )
    .bind(new_psid)
    .fetch_one(db)
    .await?;
    assert_eq!(pending, 1);
    println!(
        "round={round} workers={workers} completed={matched} p95_ms={:.1} drain_ms={} new_message_pending={pending}",
        samples[(samples.len() * 95).div_ceil(100) - 1] as f64 / 1000.0,
        drain.as_millis()
    );
    Ok(())
}

#[tokio::test]
#[ignore = "requires a fresh automarketing_test_* MySQL database"]
async fn signed_receipts_to_worker_completion() -> Result<(), Box<dyn std::error::Error>> {
    let workers = match std::env::var("AUTOMARKETING_BENCH_WORKERS").as_deref() {
        Ok("2") => 2,
        Ok("1") | Err(std::env::VarError::NotPresent) => 1,
        _ => return Err("AUTOMARKETING_BENCH_WORKERS must be 1 or 2".into()),
    };
    let db = common::fixture().await?;
    let url = std::env::var("AUTOMARKETING_MYSQL_TEST_URL")?;
    let mut web = Service(
        Command::new(env!("CARGO_BIN_EXE_web"))
            .env("AUTOMARKETING_DATABASE_URL", &url)
            .env("AUTOMARKETING_WEB_PORT", "0")
            .env("AUTOMARKETING_META_APP_SECRET", SECRET)
            .env("AUTOMARKETING_META_APP_ID", "123")
            .stdout(Stdio::piped())
            .spawn()?,
    );
    let mut line = String::new();
    BufReader::new(web.0.stdout.take().unwrap()).read_line(&mut line)?;
    let addr: std::net::SocketAddr = line.trim().strip_prefix("Listening on ").unwrap().parse()?;
    assert!(addr.ip().is_loopback());
    let endpoint = format!("http://{addr}/webhooks/meta");
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .build()?;
    for round in 0..3 {
        measure(&db, &client, &endpoint, &url, workers, round).await?;
    }
    Ok(())
}
