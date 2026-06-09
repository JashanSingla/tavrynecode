use serde_json::Value;

// ACP providers run their own commands. Advise the user rather than replay
// commands in another terminal or accepting any credentials in Agent chat.
pub(super) fn needs_interactive_terminal(update: &Value) -> bool {
    ["content", "rawOutput"]
        .iter()
        .filter_map(|key| update.get(key))
        .any(|value| has_sudo_diagnostic(value, 0))
}

fn has_sudo_diagnostic(value: &Value, depth: u8) -> bool {
    if depth == 8 {
        return false;
    }
    match value {
        Value::String(text) => text.lines().any(|line| {
            let line = line.trim();
            line.starts_with("sudo: a terminal is required to read the password")
                || line == "sudo: a password is required"
        }),
        Value::Array(values) => values
            .iter()
            .any(|value| has_sudo_diagnostic(value, depth + 1)),
        Value::Object(map) => ["stderr", "output", "text", "content"]
            .iter()
            .filter_map(|key| map.get(*key))
            .any(|value| has_sudo_diagnostic(value, depth + 1)),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn detects_known_sudo_failures_in_tool_output() {
        assert!(needs_interactive_terminal(&json!({
            "rawOutput": {"stderr": "sudo: a terminal is required to read the password; either use the -S option\n"}
        })));
        assert!(needs_interactive_terminal(&json!({
            "content": [{"type":"content","content":{"type":"text","text":"sudo: a password is required"}}]
        })));
    }

    #[test]
    fn ignores_invocation_and_unrelated_output() {
        assert!(!needs_interactive_terminal(&json!({
            "rawInput": {"command": "echo 'sudo: a password is required'"},
            "rawOutput": {"stderr": "sudo: user is not in the sudoers file"}
        })));
    }
}
