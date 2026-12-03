use automarketing::messenger::dispatch::Outgoing;
use axum::{Json, Router, http::StatusCode, routing::post};
use hmac::{Hmac, Mac};
use serde_json::{Value, json};
use sha2::Sha256;
use sqlx::MySqlPool;
use std::{
    io::{BufRead, BufReader},
    process::{Child, Command, Stdio},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
#[path = "common/messenger.rs"]
mod common;

struct Service(Child);
impl Drop for Service {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
async fn wait_run(db: &MySqlPool, mid: &str, state: &str) -> sqlx::Result<u64> {
    let start = Instant::now();
    loop {
        if let Some(id) = sqlx::query_scalar(
            "SELECT r.id FROM runs r JOIN webhook_events e ON e.id=r.webhook_event_id
            WHERE e.event_key=? AND r.status=?",
        )
        .bind(mid)
        .bind(state)
        .fetch_optional(db)
        .await?
        {
            return Ok(id);
        }
        assert!(
            start.elapsed() < Duration::from_secs(45),
            "timeout waiting for {mid} in {state}"
        );
        tokio::time::sleep(Duration::from_millis(15)).await;
    }
}
#[tokio::test]
#[ignore = "requires fresh automarketing_test_* MySQL; optional local GGUF endpoints"]
async fn worker_delivers_or_hands_off() -> Result<(), Box<dyn std::error::Error>> {
    let db = common::fixture().await?;
    sqlx::raw_sql("UPDATE cli_capabilities SET enabled=1;
        UPDATE users SET zalo_chat_ref='reviewer' WHERE id=2;
        UPDATE agent_revisions SET manifest=JSON_OBJECT('skills',JSON_ARRAY(JSON_OBJECT('id','handoff-phrases-v1','phrases',JSON_ARRAY('manager')))) WHERE id=1;").execute(&db).await?;
    if let Ok(model) = std::env::var("AUTOMARKETING_EVAL_MODEL") {
        sqlx::query("UPDATE agent_revisions SET model=?,manifest=JSON_SET(manifest,'$.messenger_assessment','local-rag-v1') WHERE id=1")
            .bind(model).execute(&db).await?;
    }
    let (sent, mut inbox) = tokio::sync::mpsc::unbounded_channel();
    let (notify, mut notices) = tokio::sync::mpsc::unbounded_channel();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let addr = listener.local_addr()?;
    let mock = Router::new()
        .route(
            "/messages",
            post(move |Json(cmd): Json<Outgoing>| {
                let status = if cmd.psid == b"uncertain" {
                    StatusCode::SERVICE_UNAVAILABLE
                } else {
                    StatusCode::OK
                };
                let receipt = format!("accepted-{}", cmd.message_id);
                sent.send(cmd).unwrap();
                async move { (status, Json(json!({"message_id":receipt}))) }
            }),
        )
        .route(
            "/botfixture/sendMessage",
            post(move |Json(msg): Json<Value>| {
                notify.send(msg).unwrap();
                async { Json(json!({"ok":true,"result":{"message_id":"local-notice"}})) }
            }),
        );
    tokio::spawn(async move { axum::serve(listener, mock).await.unwrap() });
    let url = std::env::var("AUTOMARKETING_MYSQL_TEST_URL")?;
    let mut web = Service(
        Command::new(env!("CARGO_BIN_EXE_web"))
            .env("AUTOMARKETING_DATABASE_URL", &url)
            .env("AUTOMARKETING_META_APP_SECRET", "fixture")
            .env("AUTOMARKETING_META_APP_ID", "123")
            .env("AUTOMARKETING_WEB_PORT", "0")
            .stdout(Stdio::piped())
            .spawn()?,
    );
    let mut line = String::new();
    BufReader::new(web.0.stdout.take().unwrap()).read_line(&mut line)?;
    let web_addr: std::net::SocketAddr =
        line.trim().strip_prefix("Listening on ").unwrap().parse()?;
    assert!(web_addr.ip().is_loopback());
    let base = format!("http://{web_addr}");
    let start = || -> std::io::Result<Service> {
        Ok(Service(
            Command::new(env!("CARGO_BIN_EXE_worker"))
                .env("AUTOMARKETING_DATABASE_URL", &url)
                .env("AUTOMARKETING_MESSENGER_MOCK_ADDR", addr.to_string())
                .env("AUTOMARKETING_APPROVAL_KEY", "11".repeat(32))
                .env("AUTOMARKETING_PUBLIC_ORIGIN", &base)
                .env("AUTOMARKETING_ZALO_MOCK_ORIGIN", format!("http://{addr}"))
                .spawn()?,
        ))
    };
    let mut workers = vec![start()?, start()?];
    let client = reqwest::Client::new();
    let post_event = |event: Value| {
        let body =
            json!({"object":"page","entry":[{"id":"page-A","messaging":[event]}]}).to_string();
        let mut mac = Hmac::<Sha256>::new_from_slice(b"fixture").unwrap();
        mac.update(body.as_bytes());
        client
            .post(format!("{base}/webhooks/meta"))
            .header(
                "x-hub-signature-256",
                format!("sha256={}", hex::encode(mac.finalize().into_bytes())),
            )
            .body(body)
            .send()
    };
    let input = |mid: &str, text: &str| {
        json!({"sender":{"id":mid},"recipient":{"id":"page-A"},
        "timestamp":SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis() as u64,"message":{"mid":mid,"text":text}})
    };
    let reply = "Giá SP-12?";
    let began = Instant::now();
    let first = input("auto", reply);
    post_event(first.clone()).await?.error_for_status()?;
    post_event(first).await?.error_for_status()?;
    let run = wait_run(&db, "auto", "succeeded").await?;
    println!("webhook_to_completed_ms={}", began.elapsed().as_millis());
    let cmd = inbox.try_recv()?;
    assert_eq!(
        (cmd.page.as_str(), cmd.psid.as_slice(), cmd.text.as_str()),
        ("page-A", b"auto".as_slice(), "85.000 đồng")
    );
    let used: u32 = sqlx::query_scalar("SELECT tool_calls_used FROM runs WHERE id=?")
        .bind(run)
        .fetch_one(&db)
        .await?;
    assert_eq!(used, 2);
    post_event(input("human", "manager"))
        .await?
        .error_for_status()?;
    wait_run(&db, "human", "succeeded").await?;
    let handoffs:i64=sqlx::query_scalar("SELECT COUNT(*) FROM messenger_transitions t JOIN messenger_conversations c ON c.id=t.conversation_id
        WHERE c.psid='human' AND c.mode='handoff' AND c.active_run_id IS NULL AND t.version=c.version").fetch_one(&db).await?;
    assert_eq!(handoffs, 1);
    post_event(input("uncertain", reply))
        .await?
        .error_for_status()?;
    wait_run(&db, "uncertain", "reconcile").await?;
    let cmd = inbox.try_recv()?;
    assert_eq!(cmd.psid, b"uncertain");
    workers.clear();
    workers.push(start()?);
    post_event(json!({"sender":{"id":"page-A"},"recipient":{"id":"uncertain"},
        "message":{"mid":"confirmed","text":cmd.text,"metadata":format!("automarketing:{}",cmd.message_id),"is_echo":true,"app_id":123}}))
        .await?.error_for_status()?;
    wait_run(&db, "uncertain", "succeeded").await?;
    sqlx::query("UPDATE workflows SET approver_id=2,approval_policy=JSON_OBJECT('mode','required') WHERE id=1").execute(&db).await?;
    let cookie = format!("__Host-automarketing={}", "22".repeat(32));
    let session: Value = client
        .get(format!("{base}/api/v1/sessions/current"))
        .header("cookie", &cookie)
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    for who in ["review", "changed", "withdraw"] {
        post_event(input(who, reply)).await?.error_for_status()?;
        wait_run(&db, who, "waiting_approval").await?;
        let notice = tokio::time::timeout(Duration::from_secs(12), notices.recv())
            .await?
            .unwrap();
        assert_eq!(notice["chat_id"], "reviewer");
        let link = reqwest::Url::parse(notice["text"].as_str().unwrap().lines().last().unwrap())?;
        let id = link.path().rsplit('/').next().unwrap();
        if who == "changed" {
            let mut followup = input("updated", "manager");
            followup["sender"]["id"] = json!(who);
            post_event(followup).await?.error_for_status()?;
            wait_run(&db, who, "cancelled").await?;
            wait_run(&db, "updated", "succeeded").await?;
            let superseded: String = sqlx::query_scalar("SELECT status FROM approvals WHERE id=?")
                .bind(id.parse::<u64>()?)
                .fetch_one(&db)
                .await?;
            assert_eq!(superseded, "superseded");
            continue;
        }
        workers.clear();
        client.post(format!("{base}/api/v1/approvals/{id}/decisions")).header("cookie",&cookie)
            .header("x-csrf-token",session["csrf_token"].as_str().unwrap())
            .json(&json!({"decision":"approve","revision":1,"token":link.fragment().unwrap().strip_prefix("token=").unwrap()}))
            .send().await?.error_for_status()?;
        if who == "withdraw" {
            sqlx::query("UPDATE knowledge_sources SET status='unavailable' WHERE id=1")
                .execute(&db)
                .await?;
        }
        workers.push(start()?);
        wait_run(
            &db,
            who,
            if who == "review" {
                "succeeded"
            } else {
                "cancelled"
            },
        )
        .await?;
        if who == "review" {
            assert_eq!(inbox.try_recv()?.psid, b"review");
        }
    }
    workers.clear();
    for id in ["slot", "interrupted", "spent"] {
        post_event(input(id, "manager")).await?.error_for_status()?;
        assert!(automarketing::messenger::admission::admit_one(&db).await?);
        assert!(automarketing::messenger::admission::prepare_one(&db).await?);
    }
    sqlx::raw_sql("INSERT INTO worker_leases(run_id,kind,holder,generation,process_info,expires_at)
        VALUES(1,'slot','fixture',UUID_TO_BIN(UUID()),JSON_OBJECT(),UTC_TIMESTAMP(6)+INTERVAL 5 MINUTE);
        INSERT INTO worker_leases(run_id,kind,holder,generation,process_info,expires_at)
        SELECT r.id,'slot','messenger_draft',UUID_TO_BIN(UUID()),JSON_OBJECT(),UTC_TIMESTAMP(6)-INTERVAL 1 SECOND
        FROM runs r JOIN webhook_events e ON e.id=r.webhook_event_id WHERE e.event_key IN ('interrupted','spent');
        UPDATE runs r JOIN webhook_events e ON e.id=r.webhook_event_id JOIN run_steps s ON s.run_id=r.id AND s.action='messenger_draft'
        SET r.status='running',r.tool_calls_used=(e.event_key='spent'),s.status='running' WHERE e.event_key IN ('interrupted','spent')").execute(&db).await?;
    workers.push(start()?);
    workers.push(start()?);
    wait_run(&db, "spent", "failed").await?;
    wait_run(&db, "interrupted", "queued").await?;
    wait_run(&db, "slot", "queued").await?;
    sqlx::query("DELETE FROM worker_leases WHERE run_id=1 AND holder='fixture'")
        .execute(&db)
        .await?;
    wait_run(&db, "interrupted", "succeeded").await?;
    wait_run(&db, "slot", "succeeded").await?;
    let leases: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM worker_leases")
        .fetch_one(&db)
        .await?;
    assert_eq!(leases, 0);
    assert!(inbox.try_recv().is_err());
    Ok(())
}
