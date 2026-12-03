use automarketing::zalo::ZaloNotifier;
use sqlx::MySqlPool;
use std::time::Duration;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let notifier = ZaloNotifier::from_env()?;
    let db = MySqlPool::connect(&std::env::var("AUTOMARKETING_DATABASE_URL")?).await?;
    let work = async {
        loop {
            match notifier.notify_one(&db).await {
                Ok(true) => continue,
                Ok(false) => {}
                Err(_) => eprintln!("Approval notification database operation failed"),
            }
            tokio::time::sleep(Duration::from_secs(2)).await;
        }
    };
    tokio::select! {()=work=>{},signal=tokio::signal::ctrl_c()=>signal?}
    db.close().await;
    Ok(())
}
