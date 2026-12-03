use automarketing::storage::service_pool;
use automarketing::zalo::ZaloNotifier;
use std::time::Duration;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let notifier = match args.as_slice() {
        [] => Some(ZaloNotifier::from_env()?),
        [mode] if mode == "--recovery-only" => None,
        _ => return Err("Usage: worker [--recovery-only]".into()),
    };
    let db = service_pool("AUTOMARKETING_WORKER_DB_CONNECTIONS").await?;
    let executor = if notifier.is_some() {
        automarketing::messenger::executor::Executor::from_env()?
    } else {
        None
    };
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
                let admitted = match automarketing::messenger::admission::admit_one(&db).await {
                    Ok(changed) => changed,
                    Err(_) => {
                        eprintln!("Messenger run admission failed");
                        false
                    }
                };
                let prepared = match automarketing::messenger::admission::prepare_one(&db).await {
                    Ok(changed) => changed,
                    Err(_) => {
                        eprintln!("Messenger input preparation failed");
                        false
                    }
                };
                let executed = if let Some(executor) = &executor {
                    executor
                        .tick(&db, notifier.approval_key())
                        .await
                        .unwrap_or_else(|_| {
                            eprintln!("Messenger draft execution failed");
                            false
                        })
                } else {
                    false
                };
                match notifier.notify_one(&db).await {
                    Ok(true) => continue,
                    Ok(false) => {}
                    Err(_) => eprintln!("Approval notification database operation failed"),
                }
                if admitted || prepared || executed {
                    continue;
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
