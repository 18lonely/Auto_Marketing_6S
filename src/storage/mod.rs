use sqlx::{MySql, Transaction};

/// Set a per-process connection budget while preserving SQLx's default of ten.
pub async fn service_pool(setting: &str) -> Result<sqlx::MySqlPool, Box<dyn std::error::Error>> {
    let limit = match std::env::var(setting) {
        Ok(value) => value.parse::<std::num::NonZeroU32>()?.get(),
        Err(std::env::VarError::NotPresent) => 10,
        Err(error) => return Err(error.into()),
    };
    Ok(sqlx::mysql::MySqlPoolOptions::new()
        .max_connections(limit)
        .connect(&std::env::var("AUTOMARKETING_DATABASE_URL")?)
        .await?)
}

/// Reserve on the same transaction as the worker's step-state transition.
/// Dispatch only after the caller successfully commits both changes.
pub async fn reserve_tool_call(
    transaction: &mut Transaction<'_, MySql>,
    run_id: u64,
) -> Result<bool, sqlx::Error> {
    let changed = sqlx::query(include_str!("reserve_tool_call.sql"))
        .bind(run_id)
        .execute(transaction.as_mut())
        .await?
        .rows_affected();
    Ok(changed == 1)
}
