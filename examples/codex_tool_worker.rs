//! Single-request bridge for the offline CLI integration fixture.
use automarketing::cli::codex_tool::{Binding, handle, spec};
use sqlx::MySqlPool;
use std::{
    env,
    io::{self, Read},
};

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = env::args().skip(1).collect();
    if args == ["--spec"] {
        println!("{}", spec());
        return Ok(());
    }
    let [run, thread, turn] = args.as_slice() else {
        return Err("expected run, thread and turn".into());
    };
    let binding = Binding {
        run_id: run.parse()?,
        thread_id: thread,
        turn_id: turn,
    };
    let mut bytes = Vec::new();
    io::stdin().take(65537).read_to_end(&mut bytes)?;
    if bytes.len() > 65536 {
        return Err("oversized tool request".into());
    }
    let request = serde_json::from_slice(&bytes)?;
    let pool = MySqlPool::connect(&env::var("AUTOMARKETING_MYSQL_TEST_URL")?).await?;
    println!("{}", handle(&pool, &binding, &request).await);
    Ok(())
}
