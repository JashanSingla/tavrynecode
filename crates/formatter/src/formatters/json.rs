use serde_json::Value;

use crate::engine::{FormatError, Formatter};
use crate::options::FormatOptions;

/// Native JSON formatter.
///
/// The formatter parses the document first, so invalid JSON is reported rather
/// than silently mangled. `serde_json` is compiled with `preserve_order`, which
/// keeps object keys in their original order.
pub struct JsonFormatter;

impl Formatter for JsonFormatter {
    fn language(&self) -> &'static str {
        "json"
    }

    fn format(&self, source: &str, options: &FormatOptions) -> Result<String, FormatError> {
        format_json(source, options)
    }
}

pub fn format_json(source: &str, options: &FormatOptions) -> Result<String, FormatError> {
    let value: Value = serde_json::from_str(source).map_err(|error| FormatError::Syntax {
        language: "json",
        message: error.to_string(),
    })?;

    let mut output = String::new();
    write_value(&value, 0, options, &mut output);
    if options.trailing_newline && !output.ends_with('\n') {
        output.push('\n');
    }
    Ok(output)
}

fn write_value(value: &Value, level: usize, options: &FormatOptions, output: &mut String) {
    match value {
        Value::Null => output.push_str("null"),
        Value::Bool(value) => output.push_str(if *value { "true" } else { "false" }),
        Value::Number(number) => output.push_str(&number.to_string()),
        Value::String(text) => {
            output.push_str(&serde_json::to_string(text).expect("strings always serialize"));
        }
        Value::Array(items) => write_array(items, level, options, output),
        Value::Object(map) => write_object(map, level, options, output),
    }
}

fn write_array(items: &[Value], level: usize, options: &FormatOptions, output: &mut String) {
    if items.is_empty() {
        output.push_str("[]");
        return;
    }

    if let Some(inline) = inline_scalar_array(items) {
        let width = options.indent(level).chars().count() + inline.chars().count();
        if width <= options.max_width {
            output.push_str(&inline);
            return;
        }
    }

    output.push_str("[\n");
    for (index, item) in items.iter().enumerate() {
        if index > 0 {
            output.push_str(",\n");
        }
        output.push_str(&options.indent(level + 1));
        write_value(item, level + 1, options, output);
    }
    output.push('\n');
    output.push_str(&options.indent(level));
    output.push(']');
}

fn write_object(
    map: &serde_json::Map<String, Value>,
    level: usize,
    options: &FormatOptions,
    output: &mut String,
) {
    if map.is_empty() {
        output.push_str("{}");
        return;
    }

    output.push_str("{\n");
    for (index, (key, value)) in map.iter().enumerate() {
        if index > 0 {
            output.push_str(",\n");
        }
        output.push_str(&options.indent(level + 1));
        output.push_str(&serde_json::to_string(key).expect("keys always serialize"));
        output.push_str(": ");
        write_value(value, level + 1, options, output);
    }
    output.push('\n');
    output.push_str(&options.indent(level));
    output.push('}');
}

fn inline_scalar_array(items: &[Value]) -> Option<String> {
    let mut parts = Vec::with_capacity(items.len());
    for item in items {
        let text = match item {
            Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_) => {
                serde_json::to_string(item).ok()?
            }
            _ => return None,
        };
        parts.push(text);
    }
    Some(format!("[{}]", parts.join(", ")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pretty_prints_nested_objects() {
        let source = r#"{"name":"tavryne","nested":{"enabled":true},"items":[1,2,3]}"#;
        let output = format_json(source, &FormatOptions::default()).unwrap();
        assert_eq!(
            output,
            "{\n    \"name\": \"tavryne\",\n    \"nested\": {\n        \"enabled\": true\n    },\n    \"items\": [1, 2, 3]\n}\n"
        );
    }

    #[test]
    fn preserves_key_order() {
        let source = r#"{"z":1,"a":2,"m":3}"#;
        let output = format_json(source, &FormatOptions::default()).unwrap();
        let z = output.find("\"z\"").unwrap();
        let a = output.find("\"a\"").unwrap();
        let m = output.find("\"m\"").unwrap();
        assert!(z < a && a < m);
    }

    #[test]
    fn honours_tabs_and_no_trailing_newline() {
        let options = FormatOptions {
            use_tabs: true,
            trailing_newline: false,
            ..FormatOptions::default()
        };
        let output = format_json(r#"{"a":1}"#, &options).unwrap();
        assert_eq!(output, "{\n\t\"a\": 1\n}");
    }

    #[test]
    fn long_arrays_break_across_lines() {
        let options = FormatOptions {
            max_width: 10,
            ..FormatOptions::default()
        };
        let output = format_json("[1, 2, 3, 4, 5]", &options).unwrap();
        assert!(output.contains("[\n"));
        assert!(output.contains("    1,"));
    }

    #[test]
    fn rejects_invalid_json() {
        let error = format_json("{", &FormatOptions::default()).unwrap_err();
        assert!(matches!(error, FormatError::Syntax { .. }));
    }

    #[test]
    fn formats_empty_containers() {
        assert_eq!(
            format_json(r#"{"a":[],"b":{}}"#, &FormatOptions::default()).unwrap(),
            "{\n    \"a\": [],\n    \"b\": {}\n}\n"
        );
    }
}
