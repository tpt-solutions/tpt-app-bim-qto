// SPDX-License-Identifier: MIT OR Apache-2.0
//! Runs a validated rule set over a neutral model with `tpt-c-quantities` (ADR 0008).
//!
//! The engine does the measuring. This module only chooses which numbers to keep and
//! their units. Each row is one measurement of one element, and `quantity` is the net
//! value (before waste). Gross totals stay in the engine and are not stored yet.

use tpt_c_model::Project;
use tpt_c_quantities::{QuantityKind, TakeoffEngine};

use crate::{matched_rule_index, to_quantity_rules, RuleSet, Target};

/// Classification written when an element has no classification code.
pub const UNCLASSIFIED: &str = "unclassified";

/// One measurement from a takeoff run: one quantity of one element.
#[derive(Debug, Clone, PartialEq)]
pub struct Measurement {
    pub element_id: String,
    /// The classification code, or [`UNCLASSIFIED`].
    pub classification: String,
    /// Net quantity in the SI base unit for `unit`.
    pub quantity: f64,
    pub unit: &'static str,
    /// The rule set that produced the measurement.
    pub rule_id: String,
    /// Position in the rule set's `rules` of the rule whose waste the engine applied, or `None`
    /// when no rule matched and the engine default applies.
    pub rule_index: Option<usize>,
}

/// The waste target the engine applies to a quantity kind (`QuantityRules::waste_for_kind`).
pub fn target_for_kind(kind: QuantityKind) -> Target {
    match kind {
        QuantityKind::Volume => Target::Concrete,
        QuantityKind::Length => Target::Formwork,
        QuantityKind::Mass => Target::Rebar,
        QuantityKind::Area => Target::Paint,
        QuantityKind::Count => Target::Flooring,
    }
}

/// Base unit for each quantity kind. The engine reports SI base values.
pub fn unit_of(kind: QuantityKind) -> &'static str {
    match kind {
        QuantityKind::Count => "each",
        QuantityKind::Length => "m",
        QuantityKind::Area => "m2",
        QuantityKind::Volume => "m3",
        QuantityKind::Mass => "kg",
    }
}

/// Measure every element of `project` with the rules in `set`.
///
/// `rule_set_id` is recorded on each measurement for provenance.
pub fn run(project: &Project, set: &RuleSet, rule_set_id: &str) -> Vec<Measurement> {
    let result = TakeoffEngine::with_rules(to_quantity_rules(set)).run(project);
    let mut out = Vec::new();
    for item in &result.items {
        let classification = item
            .classification
            .as_ref()
            .map(|c| c.code.clone())
            .unwrap_or_else(|| UNCLASSIFIED.to_owned());
        let element_id = item.element_id.to_string();
        for q in &item.quantities {
            let target = target_for_kind(q.net.kind());
            out.push(Measurement {
                element_id: element_id.clone(),
                classification: classification.clone(),
                quantity: q.net.base_value(),
                unit: unit_of(q.net.kind()),
                rule_id: rule_set_id.to_owned(),
                rule_index: matched_rule_index(set, target, &item.category),
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse;
    use tpt_c_model::mock::mock_project;
    use tpt_c_quantities::QuantityRules;

    const SET: &str =
        r#"{"standard":"NRM2","rules":[{"target":"concrete","category":"wall","waste":0.12}]}"#;

    #[test]
    fn one_row_per_measurement_with_units() {
        let project = mock_project(12, 3);
        let set = parse(SET).expect("valid");
        let rows = run(&project, &set, "r-1");
        assert!(!rows.is_empty(), "mock project should produce measurements");
        for row in &rows {
            assert_eq!(row.rule_id, "r-1");
            assert!(row.quantity.is_finite() && row.quantity >= 0.0, "{row:?}");
            assert!(
                ["each", "m", "m2", "m3", "kg"].contains(&row.unit),
                "{row:?}"
            );
        }
    }

    #[test]
    fn output_matches_the_engine_directly() {
        // The same engine call with the same rules must give the same totals.
        let project = mock_project(12, 3);
        let set = parse(SET).expect("valid");
        let rows = run(&project, &set, "r-1");
        let direct =
            TakeoffEngine::with_rules(QuantityRules::new().with_concrete_waste("wall", 0.12))
                .run(&project);
        for kind in [
            QuantityKind::Count,
            QuantityKind::Length,
            QuantityKind::Area,
            QuantityKind::Volume,
            QuantityKind::Mass,
        ] {
            let ours: f64 = rows
                .iter()
                .filter(|r| r.unit == unit_of(kind))
                .map(|r| r.quantity)
                .sum();
            let engine = direct.total_net(kind);
            assert!(
                (ours - engine).abs() <= 1e-9 * engine.abs().max(1.0),
                "{kind:?}: rows {ours} vs engine {engine}"
            );
        }
    }

    #[test]
    fn empty_rule_set_still_measures_with_default_waste() {
        let project = mock_project(4, 1);
        let set = parse(r#"{"standard":"Custom","rules":[]}"#).expect("valid");
        assert!(!run(&project, &set, "r-2").is_empty());
    }

    #[test]
    fn rule_index_names_the_rule_the_engine_applied() {
        let project = mock_project(12, 3);
        let set = parse(
            r#"{"standard":"Custom","rules":[
                {"target":"concrete","category":"wall","waste":0.12},
                {"target":"paint","category":"wall","waste":0.33},
                {"target":"paint","category":"slab","waste":0.21}]}"#,
        )
        .expect("valid");
        let engine = TakeoffEngine::with_rules(to_quantity_rules(&set)).run(&project);
        let rows = run(&project, &set, "r-1");

        let mut expected = Vec::new();
        for item in &engine.items {
            for q in &item.quantities {
                expected.push(matched_rule_index(
                    &set,
                    target_for_kind(q.net.kind()),
                    &item.category,
                ));
            }
        }
        assert_eq!(
            rows.len(),
            expected.len(),
            "one row per engine quantity, in order"
        );
        assert_eq!(
            rows.iter().map(|r| r.rule_index).collect::<Vec<_>>(),
            expected
        );

        // Where a rule is named, the engine must have applied exactly that rule's waste.
        let mut checked = 0;
        for item in &engine.items {
            for q in &item.quantities {
                let Some(i) =
                    matched_rule_index(&set, target_for_kind(q.net.kind()), &item.category)
                else {
                    continue;
                };
                let net = q.net.base_value();
                if net == 0.0 {
                    continue;
                }
                let ratio = q.gross().base_value() / net;
                assert!(
                    (ratio - (1.0 + set.rules[i].waste)).abs() < 1e-9,
                    "rule {i} says {} but the engine gave ratio {ratio}",
                    set.rules[i].waste
                );
                checked += 1;
            }
        }
        assert!(checked > 0, "the fixture has at least one matched quantity");
    }
}
