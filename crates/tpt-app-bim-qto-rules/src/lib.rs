// SPDX-License-Identifier: MIT OR Apache-2.0
//! Measurement rule sets for tpt-app-bim-qto (ADR 0008).
//!
//! A rule set is JSON with a standard and a list of waste rules:
//!
//! ```json
//! {"standard":"NRM2","rules":[{"target":"concrete","category":"wall","waste":0.07}]}
//! ```
//!
//! `target` names one of the five waste overrides in `tpt-c-quantities`
//! (`QuantityRules::with_*_waste`). `waste` is a ratio from 0 to 1.
//!
//! Three steps, each with its own error:
//! 1. [`parse`] checks the JSON shape with nanojson. Unknown or missing fields and wrong types fail here.
//! 2. Semantic checks (known standard and target, category text, ratio range, duplicates, limits)
//!    collect every violation with its JSON path, so a caller can show them all at once.
//! 3. [`to_quantity_rules`] maps a valid set onto `tpt-c-quantities`. This crate evaluates nothing itself.
//!
//! Serde is not used here (ADR 0012). Parsing is hand-written nanojson.

pub mod takeoff;

use std::collections::HashSet;
use std::fmt;

use nanojson::{Deserialize, ParseError, Parser, Serialize, SerializeError, Serializer, Write};
use tpt_c_quantities::QuantityRules;

/// Largest rule count a set may hold. Keeps stored JSON and validation bounded.
pub const MAX_RULES: usize = 500;
/// Longest category text, in characters, after trimming.
pub const MAX_CATEGORY_CHARS: usize = 100;
/// Longest user code text, in characters, after trimming. Codes are opaque; see [`Rule::code`].
pub const MAX_CODE_CHARS: usize = 50;
/// Longest note text, in characters, after trimming.
pub const MAX_NOTE_CHARS: usize = 500;

/// The measurement standard a set follows. Names match the `rule_sets.standard` CHECK constraint.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Standard {
    Nrm2,
    Cesmm4,
    MasterFormat,
    Custom,
}

impl Standard {
    /// Every standard, in display order.
    pub const ALL: [Standard; 4] = [
        Standard::Nrm2,
        Standard::Cesmm4,
        Standard::MasterFormat,
        Standard::Custom,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Standard::Nrm2 => "NRM2",
            Standard::Cesmm4 => "CESMM4",
            Standard::MasterFormat => "MasterFormat",
            Standard::Custom => "Custom",
        }
    }

    fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "NRM2" => Standard::Nrm2,
            "CESMM4" => Standard::Cesmm4,
            "MasterFormat" => Standard::MasterFormat,
            "Custom" => Standard::Custom,
            _ => return None,
        })
    }
}

/// Which quantity a waste rule applies to. Each maps to one override in `tpt-c-quantities`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Target {
    Concrete,
    Formwork,
    Rebar,
    Paint,
    Flooring,
}

impl Target {
    /// Every target, in display order.
    pub const ALL: [Target; 5] = [
        Target::Concrete,
        Target::Formwork,
        Target::Rebar,
        Target::Paint,
        Target::Flooring,
    ];

    /// The `tpt-c-quantities` builder method this target maps onto.
    pub fn engine_method(self) -> &'static str {
        match self {
            Target::Concrete => "with_concrete_waste",
            Target::Formwork => "with_formwork_waste",
            Target::Rebar => "with_rebar_waste",
            Target::Paint => "with_paint_waste",
            Target::Flooring => "with_flooring_waste",
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Target::Concrete => "concrete",
            Target::Formwork => "formwork",
            Target::Rebar => "rebar",
            Target::Paint => "paint",
            Target::Flooring => "flooring",
        }
    }

    fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "concrete" => Target::Concrete,
            "formwork" => Target::Formwork,
            "rebar" => Target::Rebar,
            "paint" => Target::Paint,
            "flooring" => Target::Flooring,
            _ => return None,
        })
    }
}

/// One waste rule: for elements whose category contains `category` (case-insensitive,
/// as in `tpt-c-quantities`), apply `waste` to the `target` quantity.
#[derive(Debug, Clone, PartialEq)]
pub struct Rule {
    pub target: Target,
    /// Trimmed, non-empty, at most [`MAX_CATEGORY_CHARS`] characters.
    pub category: String,
    /// Ratio in `0.0..=1.0`.
    pub waste: f64,
    /// Optional code from the user's own licensed standard (for example a NRM2 or MasterFormat
    /// number). Opaque text: this crate never checks it against any standard's code list, so no
    /// third-party codes ship with the app. Trimmed, non-empty, at most [`MAX_CODE_CHARS`].
    pub code: Option<String>,
    /// Optional plain-language reason for the waste ratio. Trimmed, non-empty,
    /// at most [`MAX_NOTE_CHARS`].
    pub note: Option<String>,
}

/// A validated rule set.
#[derive(Debug, Clone, PartialEq)]
pub struct RuleSet {
    pub standard: Standard,
    pub rules: Vec<Rule>,
}

/// One semantic problem, with the JSON path it refers to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Violation {
    pub path: String,
    pub message: String,
}

/// Why a rule set was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RuleError {
    /// The JSON does not have the rule set shape (syntax, field names, or types).
    Malformed(String),
    /// The shape is right, but these values break the rules. Never empty.
    Invalid(Vec<Violation>),
}

impl fmt::Display for RuleError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RuleError::Malformed(why) => write!(f, "malformed rule set: {why}"),
            RuleError::Invalid(vs) => {
                write!(f, "invalid rule set: {} problem(s)", vs.len())
            }
        }
    }
}

impl std::error::Error for RuleError {}

// ---------------------------------------------------------------------------
// Wire shape: strict nanojson, no semantic checks.

#[derive(Debug, Clone, PartialEq)]
struct RawRuleSet {
    standard: String,
    rules: Vec<RawRule>,
}

#[derive(Debug, Clone, PartialEq)]
struct RawRule {
    target: String,
    category: String,
    waste: f64,
    code: Option<String>,
    note: Option<String>,
}

impl From<&RuleSet> for RawRuleSet {
    fn from(set: &RuleSet) -> Self {
        RawRuleSet {
            standard: set.standard.as_str().to_owned(),
            rules: set
                .rules
                .iter()
                .map(|r| RawRule {
                    target: r.target.as_str().to_owned(),
                    category: r.category.clone(),
                    waste: r.waste,
                    code: r.code.clone(),
                    note: r.note.clone(),
                })
                .collect(),
        }
    }
}

impl Serialize for RawRuleSet {
    fn serialize<W: Write>(&self, ser: &mut Serializer<W>) -> Result<(), SerializeError<W::Error>> {
        ser.object_begin()?;
        ser.member("standard")?;
        self.standard.serialize(ser)?;
        ser.member("rules")?;
        self.rules.serialize(ser)?;
        ser.object_end()
    }
}

impl<'src> Deserialize<'src> for RawRuleSet {
    fn deserialize<'buf>(parser: &mut Parser<'src, 'buf>) -> Result<Self, ParseError> {
        let (mut standard, mut rules) = (None, None);
        parser.object_begin()?;
        while let Some(key) = parser.member()? {
            match key {
                "standard" => standard = Some(String::deserialize(parser)?),
                "rules" => {
                    let mut list = Vec::new();
                    parser.array_begin()?;
                    while parser.array_item()? {
                        list.push(RawRule::deserialize(parser)?);
                    }
                    parser.array_end()?;
                    rules = Some(list);
                }
                _ => return Err(parser.unknown_field()),
            }
        }
        parser.object_end()?;
        Ok(RawRuleSet {
            standard: standard.ok_or_else(|| parser.unknown_field())?,
            rules: rules.ok_or_else(|| parser.unknown_field())?,
        })
    }
}

impl Serialize for RawRule {
    fn serialize<W: Write>(&self, ser: &mut Serializer<W>) -> Result<(), SerializeError<W::Error>> {
        ser.object_begin()?;
        ser.member("target")?;
        self.target.serialize(ser)?;
        ser.member("category")?;
        self.category.serialize(ser)?;
        ser.member("waste")?;
        self.waste.serialize(ser)?;
        // Optional fields are written only when set, so a minimal rule stays minimal.
        if let Some(code) = &self.code {
            ser.member("code")?;
            code.serialize(ser)?;
        }
        if let Some(note) = &self.note {
            ser.member("note")?;
            note.serialize(ser)?;
        }
        ser.object_end()
    }
}

impl<'src> Deserialize<'src> for RawRule {
    fn deserialize<'buf>(parser: &mut Parser<'src, 'buf>) -> Result<Self, ParseError> {
        let (mut target, mut category, mut waste) = (None, None, None);
        let (mut code, mut note) = (None, None);
        parser.object_begin()?;
        while let Some(key) = parser.member()? {
            match key {
                "target" => target = Some(String::deserialize(parser)?),
                "category" => category = Some(String::deserialize(parser)?),
                "waste" => waste = Some(f64::deserialize(parser)?),
                "code" => code = Some(String::deserialize(parser)?),
                "note" => note = Some(String::deserialize(parser)?),
                _ => return Err(parser.unknown_field()),
            }
        }
        parser.object_end()?;
        Ok(RawRule {
            target: target.ok_or_else(|| parser.unknown_field())?,
            category: category.ok_or_else(|| parser.unknown_field())?,
            waste: waste.ok_or_else(|| parser.unknown_field())?,
            code,
            note,
        })
    }
}

// ---------------------------------------------------------------------------
// Public API.

/// Parse and validate a rule set from JSON (`{"standard","rules"}`, no name).
pub fn parse(text: &str) -> Result<RuleSet, RuleError> {
    let raw = nanojson::parse::<RawRuleSet>(text).map_err(|_| {
        RuleError::Malformed(
            "expected {\"standard\": ..., \"rules\": [...]} with no extra fields".into(),
        )
    })?;
    validate_raw(&raw, None)
}

/// Render a rule set as JSON. `parse(to_json(s))` returns `s` again.
pub fn to_json(set: &RuleSet) -> String {
    nanojson::stringify(&RawRuleSet::from(set)).unwrap_or_else(|_| "{}".to_owned())
}

/// A named rule set as sent to and from the API: `{"name","standard","rules"}`.
#[derive(Debug, Clone, PartialEq)]
pub struct Document {
    /// Trimmed, non-empty, at most [`MAX_NAME_CHARS`] characters.
    pub name: String,
    pub set: RuleSet,
}

/// Longest rule-set name, in characters, after trimming.
pub const MAX_NAME_CHARS: usize = 200;

/// Parse and validate a named rule set. Name and rule problems are reported together.
pub fn parse_document(text: &str) -> Result<Document, RuleError> {
    let raw = nanojson::parse::<RawDocument>(text).map_err(|_| {
        RuleError::Malformed(
            "expected {\"name\": ..., \"standard\": ..., \"rules\": [...]} with no extra fields"
                .into(),
        )
    })?;
    let body = RawRuleSet {
        standard: raw.standard,
        rules: raw.rules,
    };
    let set = validate_raw(&body, Some(&raw.name))?;
    Ok(Document {
        name: raw.name.trim().to_owned(),
        set,
    })
}

/// Render a named rule set as the API document. `parse_document(document_json(d))` returns `d`.
pub fn document_json(doc: &Document) -> String {
    let raw = RawDocument {
        name: doc.name.clone(),
        standard: doc.set.standard.as_str().to_owned(),
        rules: RawRuleSet::from(&doc.set).rules,
    };
    nanojson::stringify(&raw).unwrap_or_else(|_| "{}".to_owned())
}

/// The API document shape, for `parse_document`. Name is first in the output for readability.
#[derive(Debug, Clone, PartialEq)]
struct RawDocument {
    name: String,
    standard: String,
    rules: Vec<RawRule>,
}

impl Serialize for RawDocument {
    fn serialize<W: Write>(&self, ser: &mut Serializer<W>) -> Result<(), SerializeError<W::Error>> {
        ser.object_begin()?;
        ser.member("name")?;
        self.name.serialize(ser)?;
        ser.member("standard")?;
        self.standard.serialize(ser)?;
        ser.member("rules")?;
        self.rules.serialize(ser)?;
        ser.object_end()
    }
}

impl<'src> Deserialize<'src> for RawDocument {
    fn deserialize<'buf>(parser: &mut Parser<'src, 'buf>) -> Result<Self, ParseError> {
        let (mut name, mut standard, mut rules) = (None, None, None);
        parser.object_begin()?;
        while let Some(key) = parser.member()? {
            match key {
                "name" => name = Some(String::deserialize(parser)?),
                "standard" => standard = Some(String::deserialize(parser)?),
                "rules" => {
                    let mut list = Vec::new();
                    parser.array_begin()?;
                    while parser.array_item()? {
                        list.push(RawRule::deserialize(parser)?);
                    }
                    parser.array_end()?;
                    rules = Some(list);
                }
                _ => return Err(parser.unknown_field()),
            }
        }
        parser.object_end()?;
        Ok(RawDocument {
            name: name.ok_or_else(|| parser.unknown_field())?,
            standard: standard.ok_or_else(|| parser.unknown_field())?,
            rules: rules.ok_or_else(|| parser.unknown_field())?,
        })
    }
}

/// Map a validated rule set onto `tpt-c-quantities`. Rules keep their order, which decides
/// which override wins when two categories both match an element (as in the engine).
pub fn to_quantity_rules(set: &RuleSet) -> QuantityRules {
    set.rules.iter().fold(QuantityRules::new(), |q, r| {
        let waste = r.waste;
        let category = r.category.clone();
        match r.target {
            Target::Concrete => q.with_concrete_waste(category, waste),
            Target::Formwork => q.with_formwork_waste(category, waste),
            Target::Rebar => q.with_rebar_waste(category, waste),
            Target::Paint => q.with_paint_waste(category, waste),
            Target::Flooring => q.with_flooring_waste(category, waste),
        }
    })
}

/// Waste ratio the rule set gives `target` on `category`, or `None` if no rule matches.
/// Uses the same case-insensitive substring match and first-match order as the engine.
/// A convenience for checks; the engine itself uses [`to_quantity_rules`].
pub fn waste_for(set: &RuleSet, target: Target, category: &str) -> Option<f64> {
    matched_rule_index(set, target, category).map(|i| set.rules[i].waste)
}

/// Position in `set.rules` of the first rule the engine would use for `target` on `category`,
/// or `None`. The same matching as [`waste_for`], returning the position so callers can read
/// the rule's other fields (its `code` and `note`).
pub fn matched_rule_index(set: &RuleSet, target: Target, category: &str) -> Option<usize> {
    let cat = category.to_lowercase();
    set.rules
        .iter()
        .position(|r| r.target == target && cat.contains(&r.category.to_lowercase()))
}

// ---------------------------------------------------------------------------
// Semantic checks.

fn validate_raw(raw: &RawRuleSet, name: Option<&str>) -> Result<RuleSet, RuleError> {
    let mut problems: Vec<Violation> = Vec::new();
    let mut push = |path: String, message: &str| {
        problems.push(Violation {
            path,
            message: message.to_owned(),
        })
    };

    if let Some(name) = name {
        let name = name.trim();
        if name.is_empty() {
            push("name".into(), "must not be empty");
        } else if name.chars().count() > MAX_NAME_CHARS {
            push(
                "name".into(),
                &format!("must be at most {MAX_NAME_CHARS} characters"),
            );
        }
    }

    let standard = Standard::parse(&raw.standard);
    if standard.is_none() {
        push(
            "standard".into(),
            "must be one of NRM2, CESMM4, MasterFormat, Custom",
        );
    }

    if raw.rules.len() > MAX_RULES {
        push(
            "rules".into(),
            &format!("holds {} rules; the limit is {MAX_RULES}", raw.rules.len()),
        );
    }

    let mut seen: HashSet<(Target, String)> = HashSet::new();
    let mut rules = Vec::with_capacity(raw.rules.len());
    for (i, r) in raw.rules.iter().enumerate() {
        let at = |field: &str| format!("rules[{i}].{field}");

        let target = Target::parse(&r.target);
        if target.is_none() {
            push(
                at("target"),
                "must be one of concrete, formwork, rebar, paint, flooring",
            );
        }

        let category = r.category.trim();
        let category_ok = if category.is_empty() {
            push(at("category"), "must not be empty");
            false
        } else if category.chars().count() > MAX_CATEGORY_CHARS {
            push(
                at("category"),
                &format!("must be at most {MAX_CATEGORY_CHARS} characters"),
            );
            false
        } else {
            true
        };

        // Written as a range test so NaN and infinities are rejected too.
        let waste_ok = (0.0..=1.0).contains(&r.waste);
        if !waste_ok {
            push(
                at("waste"),
                "must be a ratio between 0 and 1 (0.07 means 7%, not 7)",
            );
        }

        // Optional text: when present it must carry something after trimming. An empty
        // value is refused, so a rule has one canonical form (leave the field out instead).
        let code = match &r.code {
            None => None,
            Some(text) if text.trim().is_empty() => {
                push(at("code"), "must not be empty; leave the field out instead");
                None
            }
            Some(text) if text.trim().chars().count() > MAX_CODE_CHARS => {
                push(
                    at("code"),
                    &format!("must be at most {MAX_CODE_CHARS} characters"),
                );
                None
            }
            Some(text) => Some(text.trim().to_owned()),
        };
        let note = match &r.note {
            None => None,
            Some(text) if text.trim().is_empty() => {
                push(at("note"), "must not be empty; leave the field out instead");
                None
            }
            Some(text) if text.trim().chars().count() > MAX_NOTE_CHARS => {
                push(
                    at("note"),
                    &format!("must be at most {MAX_NOTE_CHARS} characters"),
                );
                None
            }
            Some(text) => Some(text.trim().to_owned()),
        };

        if let (Some(t), true) = (target, category_ok) {
            if !seen.insert((t, category.to_lowercase())) {
                push(
                    at("category"),
                    "repeats an earlier rule with the same target and category",
                );
            }
            if waste_ok {
                rules.push(Rule {
                    target: t,
                    category: category.to_owned(),
                    waste: r.waste,
                    code,
                    note,
                });
            }
        }
    }

    match standard {
        Some(standard) if problems.is_empty() => Ok(RuleSet { standard, rules }),
        _ => Err(RuleError::Invalid(problems)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(rules: &str) -> String {
        format!(r#"{{"standard":"NRM2","rules":[{rules}]}}"#)
    }

    fn invalid_paths(text: &str) -> Vec<String> {
        match parse(text) {
            Err(RuleError::Invalid(vs)) => vs.into_iter().map(|v| v.path).collect(),
            other => panic!("expected Invalid, got {other:?}"),
        }
    }

    #[test]
    fn valid_set_parses_and_round_trips() {
        let text = set(r#"{"target":"concrete","category":" Wall ","waste":0.07}"#);
        let parsed = parse(&text).expect("valid");
        assert_eq!(parsed.standard, Standard::Nrm2);
        assert_eq!(parsed.rules[0].category, "Wall", "category is trimmed");
        assert_eq!(parse(&to_json(&parsed)).expect("round trip"), parsed);
    }

    #[test]
    fn empty_rule_list_is_a_valid_starter() {
        let parsed = parse(r#"{"standard":"Custom","rules":[]}"#).expect("valid");
        assert!(parsed.rules.is_empty());
        assert_eq!(to_json(&parsed), r#"{"standard":"Custom","rules":[]}"#);
    }

    #[test]
    fn unknown_or_missing_fields_are_malformed() {
        let extra = r#"{"standard":"NRM2","rules":[],"owner":"x"}"#;
        assert!(matches!(parse(extra), Err(RuleError::Malformed(_))));
        let missing = r#"{"standard":"NRM2"}"#;
        assert!(matches!(parse(missing), Err(RuleError::Malformed(_))));
        let extra_rule = set(r#"{"target":"paint","category":"x","waste":0.1,"colour":"y"}"#);
        assert!(matches!(parse(&extra_rule), Err(RuleError::Malformed(_))));
    }

    #[test]
    fn code_and_note_are_optional_and_round_trip() {
        let minimal = set(r#"{"target":"paint","category":"x","waste":0.1}"#);
        let parsed = parse(&minimal).expect("valid without optional fields");
        assert_eq!(
            (parsed.rules[0].code.clone(), parsed.rules[0].note.clone()),
            (None, None)
        );
        assert!(
            !to_json(&parsed).contains("code"),
            "unset fields are not written"
        );

        let full = set(
            r#"{"target":"concrete","category":"slab","waste":0.05,"code":" C25/30 ","note":" Pour loss "}"#,
        );
        let parsed = parse(&full).expect("valid with optional fields");
        assert_eq!(parsed.rules[0].code.as_deref(), Some("C25/30"), "trimmed");
        assert_eq!(
            parsed.rules[0].note.as_deref(),
            Some("Pour loss"),
            "trimmed"
        );
        assert_eq!(parse(&to_json(&parsed)).expect("round trip"), parsed);
    }

    #[test]
    fn empty_or_oversized_code_and_note_are_reported_by_path() {
        let empty = set(r#"{"target":"paint","category":"x","waste":0.1,"code":"  "}"#);
        assert_eq!(invalid_paths(&empty), vec!["rules[0].code"]);
        let long_code = "c".repeat(MAX_CODE_CHARS + 1);
        let long = set(&format!(
            r#"{{"target":"paint","category":"x","waste":0.1,"code":"{long_code}"}}"#
        ));
        assert_eq!(invalid_paths(&long), vec!["rules[0].code"]);
        let long_note = "n".repeat(MAX_NOTE_CHARS + 1);
        let note = set(&format!(
            r#"{{"target":"paint","category":"x","waste":0.1,"note":"{long_note}"}}"#
        ));
        assert_eq!(invalid_paths(&note), vec!["rules[0].note"]);
    }

    #[test]
    fn optional_fields_do_not_change_the_engine_mapping() {
        let plain = parse(&set(r#"{"target":"paint","category":"wall","waste":0.1}"#)).unwrap();
        let annotated = parse(&set(
            r#"{"target":"paint","category":"wall","waste":0.1,"code":"M20","note":"Two coats"}"#,
        ))
        .unwrap();
        // QuantityRules has no PartialEq, so compare the inputs the mapping reads.
        let inputs = |s: &RuleSet| {
            s.rules
                .iter()
                .map(|r| (r.target, r.category.clone(), r.waste))
                .collect::<Vec<_>>()
        };
        assert_eq!(inputs(&plain), inputs(&annotated));
    }

    #[test]
    fn wrong_types_are_malformed() {
        let as_string = set(r#"{"target":"paint","category":"x","waste":"0.1"}"#);
        assert!(matches!(parse(&as_string), Err(RuleError::Malformed(_))));
        assert!(matches!(parse("not json"), Err(RuleError::Malformed(_))));
        assert!(matches!(parse("[]"), Err(RuleError::Malformed(_))));
    }

    #[test]
    fn unknown_standard_and_target_are_reported_by_path() {
        let text =
            r#"{"standard":"nrm2","rules":[{"target":"volume","category":"x","waste":0.1}]}"#;
        assert_eq!(invalid_paths(text), vec!["standard", "rules[0].target"]);
    }

    #[test]
    fn standard_names_are_case_sensitive() {
        for ok in ["NRM2", "CESMM4", "MasterFormat", "Custom"] {
            assert!(
                parse(&format!(r#"{{"standard":"{ok}","rules":[]}}"#)).is_ok(),
                "{ok}"
            );
        }
        assert!(parse(r#"{"standard":"masterformat","rules":[]}"#).is_err());
    }

    #[test]
    fn waste_must_be_a_ratio() {
        for bad in ["-0.01", "1.01", "7", "100"] {
            let text = set(&format!(
                r#"{{"target":"rebar","category":"x","waste":{bad}}}"#
            ));
            assert_eq!(invalid_paths(&text), vec!["rules[0].waste"], "waste {bad}");
        }
        // Boundaries are allowed.
        for ok in ["0", "0.0", "1", "1.0"] {
            let text = set(&format!(
                r#"{{"target":"rebar","category":"x","waste":{ok}}}"#
            ));
            assert!(parse(&text).is_ok(), "waste {ok}");
        }
    }

    #[test]
    fn overflowing_number_is_rejected_one_way_or_another() {
        let text = set(r#"{"target":"rebar","category":"x","waste":1e400}"#);
        assert!(parse(&text).is_err());
    }

    #[test]
    fn category_text_is_checked_after_trimming() {
        let blank = set(r#"{"target":"paint","category":"   ","waste":0.1}"#);
        assert_eq!(invalid_paths(&blank), vec!["rules[0].category"]);
        let at_limit = "a".repeat(MAX_CATEGORY_CHARS);
        let ok = set(&format!(
            r#"{{"target":"paint","category":"{at_limit}","waste":0.1}}"#
        ));
        assert!(parse(&ok).is_ok());
        let over = "a".repeat(MAX_CATEGORY_CHARS + 1);
        let bad = set(&format!(
            r#"{{"target":"paint","category":"{over}","waste":0.1}}"#
        ));
        assert_eq!(invalid_paths(&bad), vec!["rules[0].category"]);
    }

    #[test]
    fn duplicate_target_and_category_is_rejected_case_insensitively() {
        let text = set(r#"{"target":"concrete","category":"Wall","waste":0.1},
               {"target":"concrete","category":"  wall ","waste":0.2}"#);
        assert_eq!(invalid_paths(&text), vec!["rules[1].category"]);
    }

    #[test]
    fn same_category_for_different_targets_is_fine() {
        let text = set(r#"{"target":"concrete","category":"Wall","waste":0.1},
               {"target":"formwork","category":"Wall","waste":0.2}"#);
        assert!(parse(&text).is_ok());
    }

    #[test]
    fn rule_count_limit_is_enforced() {
        let one = r#"{"target":"paint","category":"x","waste":0.1}"#;
        let many = vec![one; MAX_RULES + 1].join(",");
        let text = format!(r#"{{"standard":"Custom","rules":[{many}]}}"#);
        // Every rule after the first is also a duplicate, so the limit is not the only problem.
        let paths = invalid_paths(&text);
        assert!(paths.contains(&"rules".to_owned()), "{paths:?}");
        let exactly = vec![one; MAX_RULES].join(",");
        let ok = format!(r#"{{"standard":"Custom","rules":[{exactly}]}}"#);
        assert!(matches!(parse(&ok), Err(RuleError::Invalid(_)))); // duplicates, not size
    }

    #[test]
    fn every_problem_is_reported_together() {
        let text = r#"{"standard":"x","rules":[
            {"target":"nope","category":"","waste":2},
            {"target":"paint","category":"ok","waste":0.1}
        ]}"#;
        let paths = invalid_paths(text);
        assert_eq!(
            paths,
            vec![
                "standard",
                "rules[0].target",
                "rules[0].category",
                "rules[0].waste"
            ]
        );
    }

    #[test]
    fn mapping_matches_tpt_c_quantities_directly() {
        let text = set(r#"{"target":"concrete","category":"wall","waste":0.12},
               {"target":"rebar","category":"column","waste":0.05}"#);
        let parsed = parse(&text).expect("valid");
        let mapped = to_quantity_rules(&parsed);
        let direct = QuantityRules::new()
            .with_concrete_waste("wall", 0.12)
            .with_rebar_waste("column", 0.05);
        for cat in ["Wall", "Internal Wall", "Slab"] {
            assert_eq!(
                mapped.concrete_waste(cat),
                direct.concrete_waste(cat),
                "{cat}"
            );
            assert_eq!(mapped.rebar_waste(cat), direct.rebar_waste(cat), "{cat}");
        }
        assert_eq!(mapped.rebar_waste("Column").0, 0.05);
        // Untouched quantities keep the engine defaults.
        assert_eq!(mapped.paint_waste("Wall"), direct.paint_waste("Wall"));
    }

    #[test]
    fn waste_for_uses_the_same_matching_as_the_engine() {
        let parsed = parse(&set(
            r#"{"target":"concrete","category":"wall","waste":0.12}"#,
        ))
        .expect("valid");
        assert_eq!(
            waste_for(&parsed, Target::Concrete, "External WALL"),
            Some(0.12)
        );
        assert_eq!(waste_for(&parsed, Target::Concrete, "Slab"), None);
        assert_eq!(waste_for(&parsed, Target::Paint, "Wall"), None);
    }

    fn doc(name: &str, rules: &str) -> String {
        format!(r#"{{"name":"{name}","standard":"NRM2","rules":[{rules}]}}"#)
    }

    #[test]
    fn document_round_trips() {
        let text = doc(
            "  Ground floor  ",
            r#"{"target":"concrete","category":"slab","waste":0.05}"#,
        );
        let parsed = parse_document(&text).expect("valid");
        assert_eq!(parsed.name, "Ground floor", "name is trimmed");
        assert_eq!(
            parse_document(&document_json(&parsed)).expect("round trip"),
            parsed
        );
    }

    #[test]
    fn document_name_is_required_and_bounded() {
        let no_name = r#"{"standard":"NRM2","rules":[]}"#;
        assert!(matches!(
            parse_document(no_name),
            Err(RuleError::Malformed(_))
        ));
        assert_eq!(invalid_document_paths(&doc("   ", "")), vec!["name"]);
        let at_limit = "n".repeat(MAX_NAME_CHARS);
        assert!(parse_document(&doc(&at_limit, "")).is_ok());
        let over = "n".repeat(MAX_NAME_CHARS + 1);
        assert_eq!(invalid_document_paths(&doc(&over, "")), vec!["name"]);
    }

    #[test]
    fn document_reports_name_and_rule_problems_together() {
        let text = doc("", r#"{"target":"paint","category":"x","waste":9}"#);
        assert_eq!(
            invalid_document_paths(&text),
            vec!["name", "rules[0].waste"]
        );
    }

    fn invalid_document_paths(text: &str) -> Vec<String> {
        match parse_document(text) {
            Err(RuleError::Invalid(vs)) => vs.into_iter().map(|v| v.path).collect(),
            other => panic!("expected Invalid, got {other:?}"),
        }
    }
}
