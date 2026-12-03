use sqlx::{MySql, Transaction};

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
