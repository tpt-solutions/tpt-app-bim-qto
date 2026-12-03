// SPDX-License-Identifier: MIT OR Apache-2.0
//! Export writers for takeoff quantities (spec §1, §7, §11).
//!
//! Both formats carry the same columns, and every column is a quantity, unit or provenance
//! field. No money, rate or currency column exists here (boundary rule, spec §1).
//!
//! The writers return bytes. The server uploads them to object storage; nothing is written to
//! local disk (todo.md, object storage). `tpt-c-csv` is not used because it only reads and
//! writes cost databases, which carry money. `tpt-c-xlsx` only writes to a path, which breaks
//! the no-local-disk rule. See ADR 0016.

use crate::repo::QuantityRecord;

/// Column names, in order, shared by the CSV and XLSX writers.
pub const HEADERS: [&str; 8] = [
    "takeoff_id",
    "element_id",
    "classification",
    "quantity",
    "unit",
    "measurement_id",
    "rule_id",
    "computed_at",
];

/// One export row as text cells, in [`HEADERS`] order. `quantity` is the shortest decimal
/// that round-trips the `f64`, so spreadsheets read it back as a number.
pub fn row_cells(q: &QuantityRecord) -> [String; 8] {
    [
        q.takeoff_id.clone(),
        q.element_id.clone(),
        q.classification.clone(),
        q.quantity.to_string(),
        q.unit.clone(),
        q.measurement_id.clone(),
        q.rule_id.clone(),
        q.computed_at.to_string(),
    ]
}

/// [`to_csv`] as bytes, for the export route.
pub fn csv_bytes(rows: &[QuantityRecord]) -> Vec<u8> {
    to_csv(rows).into_bytes()
}

/// Render quantities as RFC 4180 CSV with a header line and `\r\n` line endings.
///
/// Text cells that start with `=`, `+`, `-`, `@`, tab or carriage return are prefixed with a
/// single quote, so spreadsheet apps do not run them as formulas (CSV injection). Element ids
/// and classifications come from the model, so they are not trusted.
pub fn to_csv(rows: &[QuantityRecord]) -> String {
    let mut out = String::new();
    push_line(&mut out, HEADERS.iter().map(|h| (*h).to_owned()));
    for q in rows {
        push_line(&mut out, row_cells(q).into_iter());
    }
    out
}

fn push_line(out: &mut String, cells: impl Iterator<Item = String>) {
    let mut first = true;
    for cell in cells {
        if !first {
            out.push(',');
        }
        first = false;
        out.push_str(&csv_field(&cell));
    }
    out.push_str("\r\n");
}

/// Quote a field when it holds a comma, quote, line break or a leading formula character.
fn csv_field(raw: &str) -> String {
    let guarded = if raw
        .chars()
        .next()
        .is_some_and(|c| matches!(c, '=' | '+' | '-' | '@' | '\t' | '\r'))
    {
        format!("'{raw}")
    } else {
        raw.to_owned()
    };
    if guarded.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", guarded.replace('"', "\"\""))
    } else {
        guarded
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rec(element: &str, quantity: f64) -> QuantityRecord {
        QuantityRecord {
            id: "q1".into(),
            takeoff_id: "t1".into(),
            element_id: element.into(),
            classification: "wall".into(),
            quantity,
            unit: "m2".into(),
            measurement_id: "m1".into(),
            rule_id: "r1".into(),
            computed_at: 1_700_000_000,
        }
    }

    #[test]
    fn header_and_row_layout() {
        let csv = to_csv(&[rec("wall-001", 42.5)]);
        assert_eq!(
            csv,
            "takeoff_id,element_id,classification,quantity,unit,measurement_id,rule_id,computed_at\r\n\
             t1,wall-001,wall,42.5,m2,m1,r1,1700000000\r\n"
        );
    }

    #[test]
    fn empty_export_has_only_the_header() {
        assert_eq!(to_csv(&[]).lines().count(), 1);
    }

    #[test]
    fn quotes_commas_and_line_breaks() {
        let csv = to_csv(&[rec("a,\"b\"\nc", 1.0)]);
        assert!(csv.contains("\"a,\"\"b\"\"\nc\""));
    }

    #[test]
    fn guards_formula_prefixes() {
        for prefix in ["=SUM(A1)", "+1", "-2", "@cmd", "\tx", "\rx"] {
            // None of these prefixes holds a comma or quote, so the guarded field is `'<prefix>`.
            let csv = to_csv(&[rec(prefix, 1.0)]);
            assert!(
                csv.contains(&format!("'{prefix}")),
                "not guarded: {prefix:?}"
            );
        }
    }

    #[test]
    fn plain_text_is_not_guarded() {
        assert!(to_csv(&[rec("wall-001", 1.0)]).contains("t1,wall-001,"));
    }
}
