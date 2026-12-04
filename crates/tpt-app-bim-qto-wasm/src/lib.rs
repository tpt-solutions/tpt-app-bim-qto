// SPDX-License-Identifier: MIT OR Apache-2.0
//! WASM bindings for the tpt-app-bim-qto frontend (wasm32-unknown-unknown). Spec §9.
//!
//! The frontend holds no validation logic of its own. Rule sets are checked here, by the
//! same `tpt-app-bim-qto-rules` code the API runs, so the live feedback in the rule builder
//! matches the server's 400 and 422 responses.
//!
//! Every function returns a JSON string. The frontend parses it with `JSON.parse`, so no
//! JS-side types cross the boundary.

use tpt_app_bim_qto_rules::{self as rules, RuleError, Standard, Target, Violation};
use wasm_bindgen::prelude::*;

/// Check a named rule-set document (`{"name","standard","rules"}`) as the API would.
///
/// Returns one of:
/// - `{"ok":true,"name":...,"standard":...,"rules":N}`
/// - `{"ok":false,"error":"malformed","message":...}` (JSON shape wrong; the API's 400)
/// - `{"ok":false,"error":"invalid","violations":[{"path":...,"message":...}]}` (the API's 422)
#[wasm_bindgen]
pub fn validate_rule_document(text: &str) -> String {
    match rules::parse_document(text) {
        Ok(doc) => format!(
            r#"{{"ok":true,"name":{},"standard":{},"rules":{}}}"#,
            json_string(&doc.name),
            json_string(doc.set.standard.as_str()),
            doc.set.rules.len()
        ),
        Err(RuleError::Malformed(why)) => format!(
            r#"{{"ok":false,"error":"malformed","message":{}}}"#,
            json_string(&why)
        ),
        Err(RuleError::Invalid(violations)) => format!(
            r#"{{"ok":false,"error":"invalid","violations":{}}}"#,
            violations_json(&violations)
        ),
    }
}

/// The measurement standards, as a JSON array of names in display order.
#[wasm_bindgen]
pub fn standards() -> String {
    let names: Vec<String> = Standard::ALL
        .iter()
        .map(|s| json_string(s.as_str()))
        .collect();
    format!("[{}]", names.join(","))
}

/// The waste targets, as a JSON array of `{"target","engine_method"}`. `engine_method` names the
/// `tpt-c-quantities` builder each target maps onto (`QuantityRules::with_*_waste`).
#[wasm_bindgen]
pub fn targets() -> String {
    let items: Vec<String> = Target::ALL
        .iter()
        .map(|t| {
            format!(
                r#"{{"target":{},"engine_method":{}}}"#,
                json_string(t.as_str()),
                json_string(t.engine_method())
            )
        })
        .collect();
    format!("[{}]", items.join(","))
}

/// The limits the validator enforces, so the UI can show them before the user hits one.
#[wasm_bindgen]
pub fn limits() -> String {
    format!(
        r#"{{"max_rules":{},"max_category_chars":{},"max_name_chars":{},"max_code_chars":{},"max_note_chars":{}}}"#,
        rules::MAX_RULES,
        rules::MAX_CATEGORY_CHARS,
        rules::MAX_NAME_CHARS,
        rules::MAX_CODE_CHARS,
        rules::MAX_NOTE_CHARS
    )
}

fn violations_json(violations: &[Violation]) -> String {
    let items: Vec<String> = violations
        .iter()
        .map(|v| {
            format!(
                r#"{{"path":{},"message":{}}}"#,
                json_string(&v.path),
                json_string(&v.message)
            )
        })
        .collect();
    format!("[{}]", items.join(","))
}

/// A JSON string literal for `s`, with quotes, backslashes and control characters escaped.
fn json_string(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn doc(rules: &str) -> String {
        format!(r#"{{"name":"Walls","standard":"NRM2","rules":[{rules}]}}"#)
    }

    #[test]
    fn valid_document_reports_name_standard_and_count() {
        let out = validate_rule_document(&doc(
            r#"{"target":"concrete","category":"wall","waste":0.07}"#,
        ));
        assert_eq!(
            out,
            r#"{"ok":true,"name":"Walls","standard":"NRM2","rules":1}"#
        );
    }

    #[test]
    fn invalid_document_lists_every_violation_with_path() {
        let out = validate_rule_document(&doc(
            r#"{"target":"concrete","category":"wall","waste":1.5},{"target":"paint","category":"","waste":0.1}"#,
        ));
        assert!(
            out.starts_with(r#"{"ok":false,"error":"invalid","violations":["#),
            "{out}"
        );
        assert!(out.contains(r#""path":"rules[0].waste""#), "{out}");
        assert!(out.contains(r#""path":"rules[1].category""#), "{out}");
    }

    #[test]
    fn wrong_shape_is_malformed_not_invalid() {
        let out = validate_rule_document(r#"{"name":"x","standard":"NRM2"}"#);
        assert!(
            out.starts_with(r#"{"ok":false,"error":"malformed""#),
            "{out}"
        );
    }

    #[test]
    fn error_text_with_quotes_stays_valid_json() {
        let out = validate_rule_document(r#"{"name":"a\"b"}"#);
        assert!(out.contains(r#""error":"malformed""#), "{out}");
        assert!(out.ends_with("}"), "{out}");
    }

    #[test]
    fn json_string_escapes_controls_and_quotes() {
        assert_eq!(json_string("a\"b\\c\nd\u{1}"), r#""a\"b\\c\nd\u0001""#);
    }

    #[test]
    fn standards_and_targets_list_every_variant() {
        assert_eq!(standards(), r#"["NRM2","CESMM4","MasterFormat","Custom"]"#);
        let targets = targets();
        assert!(targets.contains(r#"{"target":"concrete","engine_method":"with_concrete_waste"}"#));
        assert!(targets.contains(r#"{"target":"flooring","engine_method":"with_flooring_waste"}"#));
    }

    #[test]
    fn limits_match_the_rules_crate() {
        assert_eq!(
            limits(),
            format!(
                r#"{{"max_rules":{},"max_category_chars":{},"max_name_chars":{},"max_code_chars":{},"max_note_chars":{}}}"#,
                rules::MAX_RULES,
                rules::MAX_CATEGORY_CHARS,
                rules::MAX_NAME_CHARS,
                rules::MAX_CODE_CHARS,
                rules::MAX_NOTE_CHARS
            )
        );
    }
}
