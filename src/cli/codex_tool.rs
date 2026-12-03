//! Worker handler for the Codex app-server dynamic tool protocol.
use crate::storage::reserve_tool_call;
use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::MySqlPool;

pub const NAME: &str = "knowledge_source_ready";

pub fn spec() -> Value {
    json!({"type":"function","name":NAME,"description":"Check whether one of your knowledge sources is ready.",
        "inputSchema":{"type":"object","properties":{"sourceId":{"type":"integer","minimum":1}},
                       "required":["sourceId"],"additionalProperties":false}})
}

/// Supplied by the worker from the run and the app-server start responses.
pub struct Binding<'a> {
    pub run_id: u64,
    pub thread_id: &'a str,
    pub turn_id: &'a str,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Arguments {
    source_id: u64,
}

fn response(id: &Value, success: bool, text: &str) -> Value {
    json!({"id":id,"result":{"success":success,"contentItems":[{"type":"inputText","text":text}]}})
}

/// Handles only item/tool/call requests. Each admitted read attempt costs one slot.
pub async fn handle(pool: &MySqlPool, binding: &Binding<'_>, request: &Value) -> Value {
    let id = &request["id"];
    let p = &request["params"];
    let denied = response(id, false, "Tool unavailable for this run.");
    if !(id.is_string() || id.is_i64())
        || request["method"] != "item/tool/call"
        || p["tool"] != NAME
        || !p["namespace"].is_null()
        || p["threadId"] != binding.thread_id
        || p["turnId"] != binding.turn_id
        || p["callId"].as_str().is_none_or(str::is_empty)
    {
        return denied;
    }
    let Ok(args) = serde_json::from_value::<Arguments>(p["arguments"].clone()) else {
        return denied;
    };
    if args.source_id == 0 {
        return denied;
    }
    match read_ready(pool, binding.run_id, args.source_id).await {
        Ok(Some(true)) => response(id, true, "ready"),
        Ok(Some(false)) => response(id, true, "unavailable"),
        Ok(None) | Err(_) => denied,
    }
}

async fn read_ready(pool: &MySqlPool, run_id: u64, source_id: u64) -> sqlx::Result<Option<bool>> {
    let mut tx = pool.begin().await?;
    if !reserve_tool_call(&mut tx, run_id).await? {
        tx.rollback().await?;
        return Ok(None);
    }
    // Bind both ownership and source scope to server state. A foreign or missing
    // source yields the same denial. No paths or document content cross the CLI boundary.
    let status: Option<String> = sqlx::query_scalar(
        "SELECT s.status FROM runs r JOIN agents a ON a.id=r.agent_id AND a.owner_id=r.initiator_id
         JOIN knowledge_sources s ON s.agent_id=a.id WHERE r.id=? AND s.id=? FOR SHARE",
    )
    .bind(run_id)
    .bind(source_id)
    .fetch_optional(tx.as_mut())
    .await?;
    if status.is_none() {
        tx.rollback().await?;
        return Ok(None);
    }
    tx.commit().await?;
    Ok(status.map(|s| s == "ready"))
}
