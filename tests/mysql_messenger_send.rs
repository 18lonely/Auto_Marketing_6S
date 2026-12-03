use automarketing::messenger::dispatch::{Dispatch, Outgoing, begin_draft, dispatch_reply};
use sqlx::MySqlPool;
use std::sync::atomic::{AtomicUsize, Ordering};

#[tokio::test]
#[ignore = "requires AUTOMARKETING_MYSQL_TEST_URL pointing to a fresh automarketing_test_* database"]
async fn messenger_checks_live_state_and_sends_once() -> sqlx::Result<()> {
    let pool = MySqlPool::connect(&std::env::var("AUTOMARKETING_MYSQL_TEST_URL").unwrap()).await?;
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
    for sql in [
        include_str!("../docs/schema.mysql.sql"),
        include_str!("fixtures/budget.sql"),
        include_str!("fixtures/messenger_send.sql"),
    ] {
        sqlx::raw_sql(sql).execute(&pool).await?;
    }
    let calls = AtomicUsize::new(0);
    let provider = |m: Outgoing| {
        calls.fetch_add(1, Ordering::SeqCst);
        assert_eq!(m.page, "page-A");
        assert_eq!(m.psid, b"recipient-A");
        assert_eq!(m.text, "reply");
        assert!(m.message_id > 1);
        std::future::ready(Some(b"receipt-1".to_vec()))
    };
    for (change, restore) in [
        (
            "UPDATE messenger_conversations SET mode='handoff', version=version+1 WHERE id=1",
            "UPDATE messenger_conversations SET mode='auto', version=version+1 WHERE id=1",
        ),
        (
            "DELETE FROM resource_grants WHERE page_id=1 AND grantee_id=1 AND permission='run'",
            "INSERT INTO resource_grants(grantee_id,granted_by,page_id,permission) VALUES(1,2,1,'run')",
        ),
        (
            "UPDATE messenger_conversations SET version=version+1 WHERE id=1",
            "SELECT 1",
        ),
        (
            "UPDATE messenger_routes SET version=version+1 WHERE page_id=1",
            "SELECT 1",
        ),
        (
            "UPDATE messenger_conversations SET active_run_id=NULL WHERE id=1",
            "UPDATE messenger_conversations SET active_run_id=1 WHERE id=1",
        ),
        (
            "UPDATE runs SET tool_call_limit=0 WHERE id=1",
            "UPDATE runs SET tool_call_limit=2 WHERE id=1",
        ),
        (
            "UPDATE pages SET token_state='invalid' WHERE id=1",
            "UPDATE pages SET token_state='valid' WHERE id=1",
        ),
        (
            "UPDATE messenger_conversations SET psid='other' WHERE id=1",
            "UPDATE messenger_conversations SET psid='recipient-A' WHERE id=1",
        ),
        (
            "INSERT INTO messenger_messages(conversation_id,author,occurred_at,content,status) VALUES(1,'unknown',UTC_TIMESTAMP(6),'{}','received')",
            "UPDATE messenger_messages SET author='staff' WHERE author='unknown'",
        ),
        (
            "UPDATE runs SET snapshot='{}' WHERE id=1",
            "UPDATE runs SET snapshot='{\"approval_policy\":{\"mode\":\"immediate\"}}' WHERE id=1",
        ),
        (
            "UPDATE messenger_messages SET occurred_at=UTC_TIMESTAMP()-INTERVAL 25 HOUR WHERE id=1",
            "UPDATE messenger_messages SET occurred_at=UTC_TIMESTAMP(6) WHERE id=1",
        ),
        (
            "INSERT INTO messenger_messages(conversation_id,author,run_id,occurred_at,content,status) VALUES(1,'customer',1,UTC_TIMESTAMP(6),'{}','received')",
            "SELECT 1",
        ),
    ] {
        let draft = begin_draft(&pool, 1)
            .await?
            .expect("fixture ready for drafting");
        sqlx::query(change).execute(&pool).await?;
        assert_eq!(
            dispatch_reply(&pool, &draft, "reply", provider).await?,
            Dispatch::Blocked,
            "{change}"
        );
        sqlx::query(restore).execute(&pool).await?;
    }
    assert_eq!(calls.load(Ordering::SeqCst), 0);
    let consumed: u32 = sqlx::query_scalar("SELECT tool_calls_used FROM runs WHERE id=1")
        .fetch_one(&pool)
        .await?;
    assert_eq!(consumed, 0);
    use automarketing::messenger::inbox::{CustomerMessage, record_customer_message};
    let stale = begin_draft(&pool, 1).await?.unwrap();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as i64;
    let event = || CustomerMessage {
        page_id: 1,
        recipient: b"recipient-A",
        provider_mid: b"follow-up",
        occurred_ms: now,
        text: "updated question",
    };
    let (first, replay) = tokio::join!(
        record_customer_message(&pool, event()),
        record_customer_message(&pool, event())
    );
    assert_eq!(first?, replay?);
    assert_eq!(
        dispatch_reply(&pool, &stale, "reply", provider).await?,
        Dispatch::Blocked
    );
    let draft = begin_draft(&pool, 1).await?.unwrap();
    let (a, b) = tokio::join!(
        dispatch_reply(&pool, &draft, "reply", provider),
        dispatch_reply(&pool, &draft, "reply", provider)
    );
    assert!(matches!(
        (a?, b?),
        (Dispatch::Accepted, Dispatch::Blocked) | (Dispatch::Blocked, Dispatch::Accepted)
    ));
    assert_eq!(
        dispatch_reply(&pool, &draft, "reply", provider).await?,
        Dispatch::Blocked
    );
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    let evidence: (i64,u32) = sqlx::query_as("SELECT (SELECT COUNT(*) FROM messenger_messages WHERE author='agent' AND status='accepted' AND meta_mid='receipt-1'),tool_calls_used FROM runs WHERE id=1").fetch_one(&pool).await?;
    assert_eq!(evidence, (1, 1));
    // Next incoming webhook starts a separate run on the same conversation.
    sqlx::raw_sql("
        INSERT INTO webhook_events(page_id,event_key,topic,payload,status) VALUES(1,'event-2','message','{}','processed');
        INSERT INTO runs(workflow_id,initiator_id,agent_id,revision_id,cli_version,model,trigger_kind,webhook_event_id,snapshot,status,tool_call_limit)
            SELECT workflow_id,initiator_id,agent_id,revision_id,cli_version,model,trigger_kind,(SELECT id FROM webhook_events WHERE event_key='event-2'),snapshot,'running',2 FROM runs WHERE id=1;
        UPDATE messenger_conversations SET active_run_id=2 WHERE id=1;
        INSERT INTO messenger_messages(conversation_id,event_id,author,run_id,occurred_at,content,status)
            VALUES(1,(SELECT id FROM webhook_events WHERE event_key='event-2'),'customer',2,UTC_TIMESTAMP(6),'{}','received');").execute(&pool).await?;
    let next = begin_draft(&pool, 2).await?.unwrap();
    let unknown = dispatch_reply(&pool, &next, "reply", |_| {
        calls.fetch_add(1, Ordering::SeqCst);
        std::future::ready(None)
    })
    .await?;
    assert_eq!(unknown, Dispatch::Reconcile);
    assert_eq!(
        dispatch_reply(&pool, &next, "reply", provider).await?,
        Dispatch::Blocked
    );
    assert_eq!(calls.load(Ordering::SeqCst), 2);
    let pending: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM messenger_messages m JOIN runs r ON r.id=m.run_id WHERE r.id=2 AND r.status='reconcile' AND m.status='reconcile' AND m.meta_mid IS NULL")
        .fetch_one(&pool).await?;
    assert_eq!(pending, 1);
    Ok(())
}
