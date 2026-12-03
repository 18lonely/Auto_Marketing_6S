//! Process a bounded batch of expired Messenger approvals using the database clock.
use automarketing::messenger::dispatch::expire_next_reply;
use sqlx::MySqlPool;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let pool = MySqlPool::connect(&std::env::var("AUTOMARKETING_DATABASE_URL")?).await?;
    let mut expired = 0;
    while expired < 100 && expire_next_reply(&pool).await?.is_some() {
        expired += 1;
    }
    println!("Expired {expired} Messenger approval steps");
    Ok(())
}
