use automarketing::{messenger::dispatch::assess_draft, web};
use reqwest::Client;
use serde_json::{Value, json};
use sqlx::MySqlPool;

#[tokio::test]
#[ignore = "requires a fresh automarketing_test_* database"]
async fn page_test_is_scoped_and_has_no_delivery_effects() -> Result<(), Box<dyn std::error::Error>>
{
    let db = MySqlPool::connect(&std::env::var("AUTOMARKETING_MYSQL_TEST_URL")?).await?;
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
    for batch in [
        include_str!("../docs/schema.mysql.sql"),
        include_str!("fixtures/budget.sql"),
        include_str!("fixtures/messenger_send.sql"),
        include_str!("fixtures/messenger_test.sql"),
    ] {
        sqlx::raw_sql(batch.trim_start_matches('\u{feff}'))
            .execute(&db)
            .await?;
    }
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let base = format!("http://{}/api/v1", listener.local_addr()?);
    let router = web::router(db.clone());
    let server = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    let client = Client::new();
    let member = format!("__Host-automarketing={}", "11".repeat(32));
    let owner = format!("__Host-automarketing={}", "22".repeat(32));
    let get = |path: &str, cookie: &str| {
        client
            .get(format!("{base}/{path}"))
            .header("cookie", cookie)
    };
    let csrf = |cookie: &str| get("sessions/current", cookie).send();
    let member_session: Value = csrf(&member).await?.json().await?;
    let owner_session: Value = csrf(&owner).await?.json().await?;
    let list: Value = get("messenger/test-pages", &member)
        .send()
        .await?
        .json()
        .await?;
    assert_eq!(list.as_array().unwrap().len(), 1);
    assert_eq!(list[0]["id"], "1");
    let run = |page: u64, cookie: &str, session: &Value, question: &str, context: &str| {
        client
            .post(format!("{base}/pages/{page}/messenger/tests"))
            .header("cookie", cookie)
            .header("x-csrf-token", session["csrf_token"].as_str().unwrap())
            .json(&json!({"question":question,"context":context}))
            .send()
    };
    let question = "Giá SP-12?";
    assert_eq!(
        run(2, &member, &member_session, question, "")
            .await?
            .status(),
        403
    );
    let a: Value = run(1, &member, &member_session, question, "")
        .await?
        .error_for_status()?
        .json()
        .await?;
    let b: Value = run(2, &owner, &owner_session, question, "")
        .await?
        .error_for_status()?
        .json()
        .await?;
    assert_eq!(
        (&a["answer"], &a["source"]["id"], &a["revision"]),
        (&json!("85.000 đồng"), &json!(1), &json!(1))
    );
    assert_eq!(
        (&b["answer"], &b["source"]["id"], &b["revision"]),
        (&json!("59.000 đồng"), &json!(2), &json!(7))
    );
    sqlx::query(
        "INSERT INTO agent_revisions(agent_id,revision,cli_id,model,manifest)
        VALUES(1,2,1,'fixture',?)",
    )
    .bind(r#"{"skills":[{"id":"handoff-phrases-v1","phrases":["nhân viên"]}]}"#)
    .execute(&db)
    .await?;
    let handoff: Value = run(1, &member, &member_session, question, "Gặp nhân viên")
        .await?
        .json()
        .await?;
    assert_eq!(handoff["decision"], "handoff");
    assert_eq!(handoff["skill"], "handoff-phrases-v1");
    assert!(handoff["reason"].is_string());
    let unsupported: Value = run(1, &member, &member_session, "SP-12 có bảo hành không?", "")
        .await?
        .json()
        .await?;
    assert_eq!(unsupported["decision"], "handoff");
    assert!(unsupported["answer"].is_null());
    let untouched: (i64,i64,i64,i64,i64,u32)=sqlx::query_as("SELECT (SELECT COUNT(*) FROM runs),(SELECT COUNT(*) FROM messenger_messages),(SELECT COUNT(*) FROM notification_outbox),(SELECT COUNT(*) FROM messenger_transitions),(SELECT COUNT(*) FROM messenger_conversations WHERE mode='auto' AND version=1),tool_calls_used FROM runs WHERE id=1").fetch_one(&db).await?;
    assert_eq!(untouched, (1, 3, 0, 0, 2, 0));
    let (_, live) = assess_draft(&db, 1).await?.unwrap();
    assert_eq!(serde_json::to_value(live)?, a);
    sqlx::query("UPDATE knowledge_sources SET status='superseded' WHERE id=1")
        .execute(&db)
        .await?;
    let withdrawn: Value = run(1, &member, &member_session, question, "")
        .await?
        .json()
        .await?;
    assert_eq!(withdrawn["decision"], "handoff");
    assert!(withdrawn["source"].is_null());
    sqlx::query("DELETE FROM resource_grants WHERE permission='test'")
        .execute(&db)
        .await?;
    assert_eq!(
        run(1, &member, &member_session, question, "")
            .await?
            .status(),
        403
    );
    server.abort();
    Ok(())
}
