use sqlx::MySqlPool;
pub async fn fixture() -> Result<MySqlPool, Box<dyn std::error::Error>> {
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
        include_str!("../../docs/schema.mysql.sql"),
        include_str!("../fixtures/budget.sql"),
        include_str!("../fixtures/messenger_send.sql"),
        include_str!("../fixtures/messenger_test.sql"),
    ] {
        sqlx::raw_sql(batch.trim_start_matches('\u{feff}'))
            .execute(&db)
            .await?;
    }
    Ok(db)
}
