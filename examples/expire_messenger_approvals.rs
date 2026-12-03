//! Process a bounded batch of expired Messenger approvals using the database clock.
use automarketing::scheduler::expire_reply_batch;
use sqlx::MySqlPool;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let pool = MySqlPool::connect(&std::env::var("AUTOMARKETING_DATABASE_URL")?).await?;
    let expired = expire_reply_batch(&pool).await?;
    println!("Expired {expired} Messenger approval steps");
    Ok(())
}
