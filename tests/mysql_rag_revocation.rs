#[path = "common/messenger.rs"]
mod common;
use automarketing::web;
use axum::{Json, Router, routing::post};
use serde_json::{Value, json};
use std::net::SocketAddrV4;

#[tokio::test]
#[ignore = "requires fresh MySQL and one unused loopback port for both mock model endpoints"]
async fn discards_result_after_source_withdrawal_or_revocation()
-> Result<(), Box<dyn std::error::Error>> {
    let addr: SocketAddrV4 = std::env::var("AUTOMARKETING_EMBED_ADDR")?.parse()?;
    assert!(addr.ip().is_loopback());
    assert_eq!(addr.to_string(), std::env::var("AUTOMARKETING_CHAT_ADDR")?);
    let listener = tokio::net::TcpListener::bind(addr).await?;
    let db = common::fixture().await?;
    sqlx::query("INSERT INTO agent_revisions(agent_id,revision,cli_id,model,manifest) VALUES(1,2,1,'fixture',JSON_OBJECT('messenger_assessment','local-rag-v1'))").execute(&db).await?;
    let writer = db.clone();
    let mock=Router::new()
        .route("/v1/embeddings", post(|Json(body):Json<Value>| async move {
            assert_eq!(body["input"].as_array().unwrap().len(),2);
            assert!(!body.to_string().contains("59.000"));
            Json(json!({"model":"multilingual-e5-small","data":[{"index":1,"embedding":[1,0]},{"index":0,"embedding":[1,0]}]}))
        }))
        .route("/v1/chat/completions",post(move |Json(body):Json<Value>| {
            let db=writer.clone();
            async move {
                let payload=body["messages"].as_array().unwrap().last().unwrap()["content"].as_str().unwrap();
                if payload.contains("withdraw") {
                    sqlx::query("UPDATE knowledge_sources SET status='superseded' WHERE id=1").execute(&db).await.unwrap();
                }else{
                    sqlx::query("DELETE FROM resource_grants WHERE permission='test'").execute(&db).await.unwrap();
                }
                Json(json!({"model":"fixture","choices":[{"finish_reason":"stop","message":{"content":r#"{"span":"85.000 đồng"}"#}}]}))
            }
        }));
    let models = tokio::spawn(async move { axum::serve(listener, mock).await.unwrap() });
    let api = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let base = format!("http://{}/api/v1", api.local_addr()?);
    let router = web::router(db.clone());
    let server = tokio::spawn(async move { axum::serve(api, router).await.unwrap() });
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(8))
        .build()?;
    let cookie = format!("__Host-automarketing={}", "11".repeat(32));
    let session: Value = client
        .get(format!("{base}/sessions/current"))
        .header("cookie", &cookie)
        .send()
        .await?
        .json()
        .await?;
    for (question, status) in [("withdraw", 409), ("revoke", 403)] {
        sqlx::query("UPDATE knowledge_sources SET status='ready' WHERE id=1")
            .execute(&db)
            .await?;
        let result = client
            .post(format!("{base}/pages/1/messenger/tests"))
            .header("cookie", &cookie)
            .header("x-csrf-token", session["csrf_token"].as_str().unwrap())
            .json(&json!({"question":question}))
            .send()
            .await?;
        assert_eq!(result.status(), status);
        assert!(!result.text().await?.contains("85.000"));
    }
    server.abort();
    models.abort();
    Ok(())
}
