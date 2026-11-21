//! Formatting behaviour that spans the native formatters and their options.

use tavryne_formatter::{FormatEngine, FormatOptions};

fn engine() -> FormatEngine {
    FormatEngine::new()
}

#[test]
fn native_formatters_are_idempotent() {
    let engine = engine();
    let options = FormatOptions::default();
    let cases = [
        ("json", "{\"a\":1,\"b\":[2,3]}"),
        ("toml", "[package]\nname=\"x\"\nversion=\"0.1.0\"\n"),
        ("markdown", "# Title\n\n\n\nText   with   spaces\n"),
        ("yaml", "key:   value\nlist:\n   - one\n   - two\n"),
        ("css", "a{color:red;margin:0}\n"),
    ];

    for (language, source) in cases {
        let first = engine
            .format(language, source, &options)
            .unwrap_or_else(|error| panic!("{language}: {error}"));
        let second = engine
            .format(language, &first.text, &options)
            .unwrap_or_else(|error| panic!("{language} second pass: {error}"));
        assert_eq!(first.text, second.text, "{language} is not idempotent");
    }
}

#[test]
fn json_keeps_object_key_order() {
    let output = engine()
        .format(
            "json",
            "{\"z\":1,\"a\":2,\"m\":3}",
            &FormatOptions::default(),
        )
        .expect("format json");

    let z = output.text.find("\"z\"").expect("z");
    let a = output.text.find("\"a\"").expect("a");
    let m = output.text.find("\"m\"").expect("m");
    assert!(z < a && a < m, "key order changed: {}", output.text);
}

#[test]
fn json_formatting_matches_the_snapshot() {
    let output = engine()
        .format("json", "{\"a\":1,\"b\":[2,3]}", &FormatOptions::default())
        .expect("format json");
    insta::assert_snapshot!(output.text, @r###"
{
    "a": 1,
    "b": [2, 3]
}
"###);
}

#[test]
fn crlf_is_preserved_by_line_oriented_formatters() {
    let engine = engine();
    let output = engine
        .format(
            "toml",
            "[package]\r\nname=\"x\"\r\nversion=\"0.1.0\"\r\n",
            &FormatOptions::default(),
        )
        .expect("format toml");
    assert!(output.text.contains("\r\n"));
    assert!(!output.text.replace("\r\n", "").contains('\n'));
}

#[test]
fn invalid_documents_are_reported_without_modification() {
    let engine = engine();
    let error = engine
        .format("json", "{\"a\": }", &FormatOptions::default())
        .expect_err("invalid json");
    assert!(error.to_string().contains("json"));
}

#[test]
fn range_formatting_leaves_the_surrounding_text_alone() {
    let engine = engine();
    let source = "prefix\n{\"a\":1}\nsuffix";
    let start = "prefix\n".chars().count();
    let end = start + "{\"a\":1}".chars().count();

    let output = engine
        .format_range("json", source, start, end, &FormatOptions::default())
        .expect("format range");
    assert_eq!(output.text, "prefix\n{\n    \"a\": 1\n}\nsuffix");
    let edit = output.edit.expect("edit");
    assert_eq!(edit.start, start);
    assert_eq!(edit.end, end);
}
