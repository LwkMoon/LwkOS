//! His brains. Until one is connected he lives without.

use serde_json::{Value, json};

pub fn call(name: &str, _args: &Value) -> Result<Value, String> {
    Ok(match name {
        "mind_status" => json!("missing"),
        "mind_brains" => json!({ "claude": false, "free": false }),
        "mind_past" => json!({ "chats": 0, "since": "" }),
        "mind_stop" | "mind_reset" | "free_left" => Value::Null,
        _ => return Err("missing".into()),
    })
}
