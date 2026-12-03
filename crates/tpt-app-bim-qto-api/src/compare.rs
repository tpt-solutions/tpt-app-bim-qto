// SPDX-License-Identifier: MIT OR Apache-2.0
//! Diff between two takeoffs' quantities (spec §1, §7; todo.md, version comparison).
//!
//! A quantity is matched by `(element_id, unit)`, so a volume and an area for the same element
//! are different rows. Repeated keys pair up in stored order, and any extras count as added or
//! removed. Nothing here touches money or rates.

use std::collections::BTreeMap;

use crate::repo::QuantityRecord;

/// The result of comparing a base takeoff with another one.
#[derive(Debug, Default, PartialEq)]
pub struct Diff<'a> {
    /// Present only in the other takeoff.
    pub added: Vec<&'a QuantityRecord>,
    /// Present only in the base takeoff.
    pub removed: Vec<&'a QuantityRecord>,
    /// Present in both, with a different value or classification: `(base, other)`.
    pub changed: Vec<(&'a QuantityRecord, &'a QuantityRecord)>,
    /// Present in both with the same value and classification.
    pub unchanged: usize,
}

fn key(q: &QuantityRecord) -> (&str, &str) {
    (q.element_id.as_str(), q.unit.as_str())
}

/// Compares `base` with `other`.
pub fn diff<'a>(base: &'a [QuantityRecord], other: &'a [QuantityRecord]) -> Diff<'a> {
    /// For each `(element, unit)`: the base quantities, then the other takeoff's.
    type Groups<'a> =
        BTreeMap<(&'a str, &'a str), (Vec<&'a QuantityRecord>, Vec<&'a QuantityRecord>)>;
    let mut groups: Groups<'a> = BTreeMap::new();
    for q in base {
        groups.entry(key(q)).or_default().0.push(q);
    }
    for q in other {
        groups.entry(key(q)).or_default().1.push(q);
    }

    let mut out = Diff::default();
    for (old, new) in groups.values() {
        let paired = old.len().min(new.len());
        for i in 0..paired {
            let (a, b) = (old[i], new[i]);
            if a.quantity == b.quantity && a.classification == b.classification {
                out.unchanged += 1;
            } else {
                out.changed.push((a, b));
            }
        }
        out.removed.extend(old.iter().skip(paired).copied());
        out.added.extend(new.iter().skip(paired).copied());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn q(element: &str, unit: &str, value: f64) -> QuantityRecord {
        QuantityRecord {
            id: format!("q-{element}-{unit}"),
            takeoff_id: "t".into(),
            element_id: element.into(),
            classification: "unclassified".into(),
            quantity: value,
            unit: unit.into(),
            measurement_id: "m".into(),
            rule_id: "r".into(),
            computed_at: 0,
        }
    }

    #[test]
    fn identical_takeoffs_have_no_differences() {
        let a = vec![q("e1", "m3", 1.0), q("e2", "m3", 2.0)];
        let same = a.clone();
        let d = diff(&a, &same);
        assert!(d.added.is_empty() && d.removed.is_empty() && d.changed.is_empty());
        assert_eq!(d.unchanged, 2);
    }

    #[test]
    fn added_removed_and_changed_are_reported() {
        let base = vec![q("e1", "m3", 1.0), q("e2", "m3", 2.0)];
        let other = vec![q("e2", "m3", 2.5), q("e3", "m3", 4.0)];
        let d = diff(&base, &other);
        assert_eq!(
            d.removed
                .iter()
                .map(|x| x.element_id.as_str())
                .collect::<Vec<_>>(),
            ["e1"]
        );
        assert_eq!(
            d.added
                .iter()
                .map(|x| x.element_id.as_str())
                .collect::<Vec<_>>(),
            ["e3"]
        );
        assert_eq!(d.changed.len(), 1);
        assert_eq!(
            (d.changed[0].0.quantity, d.changed[0].1.quantity),
            (2.0, 2.5)
        );
        assert_eq!(d.unchanged, 0);
    }

    #[test]
    fn same_element_in_different_units_is_not_confused() {
        let base = vec![q("e1", "m3", 1.0)];
        let other = vec![q("e1", "m2", 1.0)];
        let d = diff(&base, &other);
        assert_eq!(d.removed.len(), 1);
        assert_eq!(d.added.len(), 1);
        assert!(d.changed.is_empty());
    }

    #[test]
    fn repeated_keys_pair_in_order_and_extras_are_added_or_removed() {
        let base = vec![q("e1", "m3", 1.0), q("e1", "m3", 2.0)];
        let other = vec![q("e1", "m3", 1.0), q("e1", "m3", 9.0), q("e1", "m3", 3.0)];
        let d = diff(&base, &other);
        assert_eq!(d.unchanged, 1);
        assert_eq!(d.changed.len(), 1);
        assert_eq!(d.added.len(), 1);
        assert!(d.removed.is_empty());
    }
}
