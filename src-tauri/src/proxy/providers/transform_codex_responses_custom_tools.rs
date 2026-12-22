//! Normalize historical Codex custom-tool items for strict native Responses
//! relays that only accept the standard function-call pair.
//!
//! CC Switch's Chat bridge can leave `custom_tool_call` /
//! `custom_tool_call_output` items in a Codex thread (notably for freeform
//! `apply_patch`). Native Responses normally supports those items, but some
//! OpenAI-compatible relays reject them with HTTP 400. Convert only those two
//! input item types; keep the call/output pairing and all unrelated fields.

use serde_json::{json, Map, Value};

/// Convert historical custom-tool calls and outputs to standard function-call
/// items. Returns the number of converted items.
pub fn convert_custom_tool_history(body: &mut Value) -> usize {
    let Some(input) = body.get_mut("input").and_then(Value::as_array_mut) else {
        return 0;
    };
    let mut converted = 0;
    for item in input {
        if convert_item(item) {
            converted += 1;
        }
    }
    converted
}

fn convert_item(item: &mut Value) -> bool {
    let Some(object) = item.as_object_mut() else {
        return false;
    };
    match object.get("type").and_then(Value::as_str) {
        Some("custom_tool_call") => {
            let input = object
                .remove("input")
                .unwrap_or_else(|| Value::String(String::new()));
            let raw_input = match input {
                Value::String(text) => text,
                other => other.to_string(),
            };
            let mut arguments = Map::new();
            arguments.insert("input".to_string(), Value::String(raw_input));

            object.insert("type".to_string(), json!("function_call"));
            object.insert(
                "arguments".to_string(),
                Value::String(Value::Object(arguments).to_string()),
            );
            true
        }
        Some("custom_tool_call_output") => {
            object.insert("type".to_string(), json!("function_call_output"));
            true
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_custom_tool_pair_and_preserves_payload_fields() {
        let patch = "*** Begin Patch\n*** End Patch";
        let mut body = json!({
            "input": [
                {
                    "type": "custom_tool_call",
                    "id": "ctc_1",
                    "status": "completed",
                    "call_id": "call_1",
                    "name": "apply_patch",
                    "input": patch,
                    "extra": "kept"
                },
                {
                    "type": "custom_tool_call_output",
                    "id": "ctco_1",
                    "call_id": "call_1",
                    "output": [{"type": "input_text", "text": "Success."}]
                }
            ]
        });

        assert_eq!(convert_custom_tool_history(&mut body), 2);
        assert_eq!(
            body["input"][0],
            json!({
                "type": "function_call",
                "id": "ctc_1",
                "status": "completed",
                "call_id": "call_1",
                "name": "apply_patch",
                "arguments": "{\"input\":\"*** Begin Patch\\n*** End Patch\"}",
                "extra": "kept"
            })
        );
        assert_eq!(
            body["input"][1],
            json!({
                "type": "function_call_output",
                "id": "ctco_1",
                "call_id": "call_1",
                "output": [{"type": "input_text", "text": "Success."}]
            })
        );
    }

    #[test]
    fn leaves_standard_items_and_other_history_byte_identical() {
        let mut body = json!({
            "input": [
                {"type": "message", "role": "user", "content": "patch it"},
                {
                    "type": "function_call",
                    "call_id": "call_1",
                    "name": "shell",
                    "arguments": "{}"
                },
                {"type": "function_call_output", "call_id": "call_1", "output": "ok"}
            ]
        });
        let before = body.to_string();

        assert_eq!(convert_custom_tool_history(&mut body), 0);
        assert_eq!(body.to_string(), before);
    }

    #[test]
    fn missing_and_non_string_inputs_produce_valid_json_arguments() {
        let mut body = json!({
            "input": [
                {"type": "custom_tool_call", "call_id": "c1", "name": "apply_patch"},
                {
                    "type": "custom_tool_call",
                    "call_id": "c2",
                    "name": "apply_patch",
                    "input": {"patch": ["a"]}
                }
            ]
        });

        assert_eq!(convert_custom_tool_history(&mut body), 2);
        assert_eq!(
            serde_json::from_str::<Value>(body["input"][0]["arguments"].as_str().unwrap()).unwrap(),
            json!({"input": ""})
        );
        assert_eq!(
            serde_json::from_str::<Value>(body["input"][1]["arguments"].as_str().unwrap()).unwrap(),
            json!({"input": "{\"patch\":[\"a\"]}"})
        );
    }
}
