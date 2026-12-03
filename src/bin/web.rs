use sqlx::MySqlPool;
use std::net::{Ipv4Addr, SocketAddrV4};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let db = MySqlPool::connect(&std::env::var("AUTOMARKETING_DATABASE_URL")?).await?;
    let port = std::env::var("AUTOMARKETING_WEB_PORT")
        .unwrap_or_else(|_| "8080".into())
        .parse()?;
    let listener =
        tokio::net::TcpListener::bind(SocketAddrV4::new(Ipv4Addr::LOCALHOST, port)).await?;
    println!("Listening on {}", listener.local_addr()?);
    axum::serve(listener, automarketing::web::router(db))
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
        })
        .await?;
    Ok(())
}
