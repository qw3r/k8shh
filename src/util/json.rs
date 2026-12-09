use serde_json::Value;

/// Returns true only for values that are JSON objects or arrays — the cases
/// where pretty-printing is meaningful. Scalars like `"123"` or `"true"` are
/// intentionally treated as plain strings.
pub fn is_json(text: &str) -> bool {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return false;
    }
    if !trimmed.starts_with('{') && !trimmed.starts_with('[') {
        return false;
    }
    serde_json::from_str::<Value>(trimmed).is_ok()
}

/// Pretty-print JSON with 2-space indent; returns the input unchanged if not JSON.
pub fn pretty(text: &str) -> String {
    match serde_json::from_str::<Value>(text) {
        Ok(val) => serde_json::to_string_pretty(&val).unwrap_or_else(|_| text.to_string()),
        Err(_) => text.to_string(),
    }
}

/// Collapse JSON to a single line; returns the input unchanged if not JSON.
pub fn minify(text: &str) -> String {
    match serde_json::from_str::<Value>(text) {
        Ok(val) => serde_json::to_string(&val).unwrap_or_else(|_| text.to_string()),
        Err(_) => text.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn is_json_accepts_objects_and_arrays_only() {
        assert!(is_json(r#"{"a": 1}"#));
        assert!(is_json("  [1, 2, 3]  "));
        assert!(!is_json("123"));
        assert!(!is_json(r#""hello""#));
        assert!(!is_json("true"));
        assert!(!is_json(""));
        assert!(!is_json("{invalid"));
    }

    #[test]
    fn pretty_and_minify_roundtrip() {
        let compact = r#"{"a":1,"b":[true,null]}"#;
        let indented = pretty(compact);
        assert!(indented.contains('\n'));
        assert_eq!(minify(&indented), compact);
        assert_eq!(pretty("not json"), "not json");
        assert_eq!(minify("not json"), "not json");
    }
}
