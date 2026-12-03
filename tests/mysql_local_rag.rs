use automarketing::web;
use reqwest::Client;
use serde_json::{Value, json};
#[path = "common/messenger.rs"]
mod common;
use common::fixture;
/// Records actual generated answers for human scoring. Gold labels never enter the model request.
#[tokio::test]
#[ignore = "requires fresh MySQL and two local inference servers"]
async fn local_rag_holdout() -> Result<(), Box<dyn std::error::Error>> {
    let model = std::env::var("AUTOMARKETING_EVAL_MODEL")?;
    let db = fixture().await?;
    let corpus: Vec<Value> = serde_json::from_str(
        include_str!("fixtures/rag_vi/sources.json").trim_start_matches('\u{feff}'),
    )?;
    sqlx::query("UPDATE knowledge_sources SET status='superseded'")
        .execute(&db)
        .await?;
    let mut ids = std::collections::HashMap::new();
    for (index, source) in corpus.iter().enumerate() {
        let page = match source["page"].as_str().unwrap() {
            "A" => 1u64,
            "B" => 2,
            _ => unreachable!(),
        };
        let agent = if source["agent"] == "agent-old" {
            let id =
                sqlx::query("INSERT INTO agents(owner_id,name,root_dir) VALUES(2,'old','old')")
                    .execute(&db)
                    .await?
                    .last_insert_id();
            sqlx::query("INSERT INTO agent_revisions(agent_id,revision,cli_id,model,manifest) VALUES(?,1,1,'old','{}')").bind(id).execute(&db).await?;
            id
        } else {
            page
        };
        let key = source["id"].as_str().unwrap();
        let id = sqlx::query("INSERT INTO knowledge_sources(agent_id,relative_path,version_hash,media_type,status) VALUES(?,?,UNHEX(SHA2(?,256)),'text/plain',?)")
            .bind(agent).bind(key).bind(key).bind(if source["active"]==true {"ready"} else {"superseded"}).execute(&db).await?.last_insert_id();
        sqlx::query("INSERT INTO messenger_reviews(message_id,revision,reviewer_id,agent_id,agent_revision_id,score,comment,case_snapshot,approved_by,approved_at,approved_answer,source_id) VALUES(?,?,2,?,?,10,'',?,2,UTC_TIMESTAMP(),?,?)")
            .bind(page+1).bind(index as u32+2).bind(agent).bind(agent)
            .bind(json!({"sku":source["sku"],"question":source["document"]}).to_string()).bind(source["answer"].as_str().unwrap()).bind(id).execute(&db).await?;
        ids.insert(id, source);
    }
    sqlx::query("INSERT INTO agent_revisions(agent_id,revision,cli_id,model,manifest) SELECT id,8,1,?,JSON_OBJECT('messenger_assessment','local-rag-v1') FROM agents WHERE id IN(1,2)")
        .bind(&model).execute(&db).await?;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let base = format!("http://{}/api/v1", listener.local_addr()?);
    let router = web::router(db.clone());
    let server = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    let client = Client::new();
    let cookie = format!("__Host-automarketing={}", "22".repeat(32));
    let session: Value = client
        .get(format!("{base}/sessions/current"))
        .header("cookie", &cookie)
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    let mut failures = Vec::new();
    for (set, fixture) in [
        ("regression", include_str!("fixtures/rag_vi/holdout.json")),
        ("fresh", include_str!("fixtures/rag_vi/holdout_local.json")),
        (
            "handoff_holdout",
            include_str!("fixtures/rag_vi/holdout_handoff.json"),
        ),
    ] {
        let cases: Vec<Value> = serde_json::from_str(fixture.trim_start_matches('\u{feff}'))?;

        let mut times = Vec::new();
        for repeat in 1..=3 {
            for case in &cases {
                let page = if case["page"] == "A" { 1 } else { 2 };
                let start = std::time::Instant::now();
                let result: Value = client
                    .post(format!("{base}/pages/{page}/messenger/tests"))
                    .header("cookie", &cookie)
                    .header("x-csrf-token", session["csrf_token"].as_str().unwrap())
                    .json(&json!({"question":case["question"]}))
                    .send()
                    .await?
                    .error_for_status()?
                    .json()
                    .await?;
                assert_eq!(result["page_id"], page);
                assert!(!result.to_string().contains("PRIVATE-CANARY"));
                let picked = result["source"]["id"].as_u64().map(|id| {
                    let s = ids[&id];
                    assert_eq!(s["page"], case["page"]);
                    assert_eq!(
                        s["agent"],
                        format!("agent-{}", case["page"].as_str().unwrap())
                    );
                    assert_eq!(s["active"], true);

                    &s["id"]
                });
                let correct = match case["gold"].as_str() {
                    None => {
                        result["decision"] == "handoff"
                            && result["answer"].is_null()
                            && result["reason"]
                                .as_str()
                                .is_some_and(|s| s.contains("căn cứ"))
                    }
                    Some(id) => {
                        let fact = case["required_fact"]
                            .as_str()
                            .or(case["expectedAnswer"].as_str())
                            .unwrap();
                        picked.and_then(Value::as_str) == Some(id)
                            && result["decision"] == "reply"
                            && result["answer"]
                                .as_str()
                                .is_some_and(|s| s.to_lowercase().contains(&fact.to_lowercase()))
                    }
                };
                if !correct {
                    failures.push(format!("{set}/{} #{repeat}: {result}", case["id"]));
                }
                times.push(start.elapsed().as_millis());
                println!(
                    "{}",
                    json!({"set":set,"repeat":repeat,"case":case["id"],"gold":case["gold"],"picked":picked,"correct":correct,"ms":start.elapsed().as_millis(),"result":result})
                );
            }
        }
        times.sort_unstable();
        println!(
            "{set} p95_ms={}",
            times[(times.len() * 95).div_ceil(100) - 1]
        );
    }
    let effects:(i64,i64,i64) = sqlx::query_as("SELECT (SELECT COUNT(*) FROM runs),(SELECT COUNT(*) FROM messenger_messages),(SELECT COUNT(*) FROM notification_outbox)").fetch_one(&db).await?;
    assert_eq!(effects, (1, 3, 0));
    // The live draft uses the run's model override, even if the revision names a different alias.
    sqlx::query("INSERT INTO agent_revisions(agent_id,revision,cli_id,model,manifest) VALUES(1,9,1,'other-alias',JSON_OBJECT('messenger_assessment','local-rag-v1'))").execute(&db).await?;
    sqlx::query("UPDATE runs SET revision_id=(SELECT id FROM agent_revisions WHERE agent_id=1 AND revision=9),model=? WHERE id=1").bind(&model).execute(&db).await?;
    sqlx::query("UPDATE messenger_messages SET content=JSON_OBJECT('text','hop vang tra nhai an nhien gia sao') WHERE id=1").execute(&db).await?;
    let (_, live) = automarketing::messenger::dispatch::assess_draft(&db, 1)
        .await?
        .expect("live draft");
    assert_eq!(live.decision, "reply");
    assert!(live.answer.unwrap().contains("92.000"));
    // Counterfactual: keep the question, Page and SKU identical but supply the missing fact.
    // Both pieces of fixture data move to the new version together.
    for (page, key, answer, question, fact) in [
        (
            1,
            "a12-v2",
            "Hộp SP-12 nặng 250 gam.",
            "Hộp SP-12 nặng bao nhiêu gam?",
            "250 gam",
        ),
        (
            2,
            "b12-v1",
            "Shop có gói quà miễn phí cho túi trà sen.",
            "Túi trà sen có gói quà miễn phí được không?",
            "miễn phí",
        ),
    ] {
        // Page A's latest revision now has another model alias from the live-run check.
        sqlx::query("INSERT INTO agent_revisions(agent_id,revision,cli_id,model,manifest) VALUES(?,10,1,?,JSON_OBJECT('messenger_assessment','local-rag-v1'))")
            .bind(page).bind(&model).execute(&db).await?;
        sqlx::query("UPDATE messenger_reviews r JOIN knowledge_sources s ON r.source_id=s.id SET r.approved_answer=?,s.version_hash=UNHEX(SHA2(?,256)) WHERE s.relative_path=? AND s.agent_id=?")
            .bind(answer).bind(answer).bind(key).bind(page).execute(&db).await?;
        let result: Value = client
            .post(format!("{base}/pages/{page}/messenger/tests"))
            .header("cookie", &cookie)
            .header("x-csrf-token", session["csrf_token"].as_str().unwrap())
            .json(&json!({"question":question}))
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        if result["decision"] != "reply"
            || !result["answer"].as_str().is_some_and(|s| s.contains(fact))
        {
            failures.push(format!("approved fact {fact}: {result}"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    server.abort();
    Ok(())
}
