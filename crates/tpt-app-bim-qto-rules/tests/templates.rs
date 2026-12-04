// SPDX-License-Identifier: MIT OR Apache-2.0
//! Every rule template under `docs/rule-templates/` must parse against the rule
//! schema (ADR 0008). `cargo test` runs this in CI, so a template that drifts from
//! the schema fails the build.

use std::fs;
use std::path::Path;

use tpt_app_bim_qto_rules::{parse_document, Standard};

fn templates_dir() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/rule-templates")
}

#[test]
fn every_template_parses_against_the_schema() {
    let dir = templates_dir();
    let mut checked = 0;
    for entry in fs::read_dir(&dir).expect("docs/rule-templates exists") {
        let path = entry.expect("readable entry").path();
        let is_template = path.extension().and_then(|e| e.to_str()) == Some("json")
            && !path.to_string_lossy().ends_with(".schema.json");
        if !is_template {
            continue;
        }
        let text = fs::read_to_string(&path).expect("template is readable");
        if let Err(err) = parse_document(&text) {
            panic!("{} does not match the rule schema: {err}", path.display());
        }
        checked += 1;
    }
    assert!(checked > 0, "no templates found in {}", dir.display());
}

#[test]
fn custom_starter_is_custom_and_covers_every_target() {
    let text = fs::read_to_string(templates_dir().join("custom-starter.json")).unwrap();
    let doc = parse_document(&text).expect("starter parses");
    assert_eq!(doc.name, "Custom starter");
    assert_eq!(doc.set.standard, Standard::Custom);
    assert_eq!(doc.set.rules.len(), 5, "one rule per waste target");
}

#[test]
fn building_elements_template_covers_every_target() {
    use tpt_app_bim_qto_rules::Target;
    let text = fs::read_to_string(templates_dir().join("tpt-building-elements.json")).unwrap();
    let doc = parse_document(&text).expect("template parses");
    for target in Target::ALL {
        assert!(
            doc.set.rules.iter().any(|r| r.target == target),
            "no rule for {}",
            target.as_str()
        );
    }
    assert!(
        doc.set.rules.iter().all(|r| r.note.is_some()),
        "every rule in the starter explains its waste"
    );
}
