//! Scheduled maintenance of waiting Messenger runs.
use crate::messenger::dispatch::expire_next_reply;
use sqlx::MySqlPool;

pub const BATCH_LIMIT: u32 = 100;

pub async fn expire_reply_batch(pool: &MySqlPool) -> sqlx::Result<u32> {
    let mut count = 0;
    while count < BATCH_LIMIT && expire_next_reply(pool).await?.is_some() {
        count += 1;
    }
    Ok(count)
}
