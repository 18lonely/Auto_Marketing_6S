use automarketing::scheduler::{BATCH_LIMIT, expire_reply_batch};
use sqlx::mysql::MySqlPoolOptions;
use std::time::Duration;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let url = std::env::var("AUTOMARKETING_DATABASE_URL")?;
    let pool = MySqlPoolOptions::new()
        .max_connections(1)
        .connect_lazy(&url)?;
    let shutdown = tokio::signal::ctrl_c();
    tokio::pin!(shutdown);
    let maintenance = async {
        loop {
            match expire_reply_batch(&pool).await {
                Ok(count) => {
                    if count > 0 {
                        println!("Expired {count} Messenger approval steps");
                    }
                    if count == BATCH_LIMIT {
                        continue;
                    }
                }
                Err(err) => eprintln!("Messenger approval sweep failed: {err}"),
            }
            tokio::time::sleep(Duration::from_secs(5)).await;
        }
    };
    tokio::select! {
        result = &mut shutdown => result?,
        () = maintenance => {}
    }
    pool.close().await;
    Ok(())
}
