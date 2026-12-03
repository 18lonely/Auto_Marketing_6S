use automarketing::zalo::ZaloNotifier;
use sqlx::MySqlPool;
use std::time::Duration;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let notifier = match args.as_slice() {
        [] => Some(ZaloNotifier::from_env()?),
        [mode] if mode == "--recovery-only" => None,
        _ => return Err("Usage: worker [--recovery-only]".into()),
    };
    let db = MySqlPool::connect(&std::env::var("AUTOMARKETING_DATABASE_URL")?).await?;
    let work = async {
        loop {
            let recovered = match automarketing::messenger::recovery::flag_abandoned_send(&db).await
            {
                Ok(changed) => changed,
                Err(_) => {
                    eprintln!("Messenger recovery database operation failed");
                    false
                }
            };
            let advanced = match automarketing::messenger::receipts::reconcile_one(&db).await {
                Ok(changed) => changed,
                Err(_) => {
                    eprintln!("Messenger receipt reconciliation failed");
                    false
                }
            };
            if let Some(ref notifier) = notifier {
                match notifier.notify_one(&db).await {
                    Ok(true) => continue,
                    Ok(false) => {}
                    Err(_) => eprintln!("Approval notification database operation failed"),
                }
            }
            if recovered || advanced {
                continue;
            }
            tokio::time::sleep(Duration::from_secs(2)).await;
        }
    };
    tokio::select! {()=work=>{},signal=tokio::signal::ctrl_c()=>signal?}
    db.close().await;
    Ok(())
}
