# ADR 0021: Quantity export carries each rule's code and note

Status: Accepted (2026-12-04). Follows ADR 0020, which added `code` and `note` to rules but did not export them. Extends ADR 0016 (export columns).

## Context

A quantity records the rule set it came from (`rule_id`), but not the rule inside that set. The export therefore could not say which rule's `code` and `note` applied. Estimators need those on the export to tie a quantity to their own standard's code and to the reason for the waste.

The engine (`tpt-c-quantities`) applies waste by quantity kind, and each kind maps to one of the five waste targets:

| Quantity kind | Unit | Waste target |
|---|---|---|
| Volume | m3 | concrete |
| Length | m | formwork |
| Mass | kg | rebar |
| Area | m2 | paint |
| Count | each | flooring |

Matching is a case-insensitive substring of the element category, and the first rule in order wins. So for each measurement the one rule the engine used can be found from three things: the unit (which gives the target), the element category, and the rule order.

## Decision

1. **Store the matched rule's position.** Each measurement gets `rule_index`: the position in the rule set's `rules` array of the rule whose waste the engine applied. It is `NULL` when no rule matched and the engine default applied. It is a position, not copied text, so the rule set stays the single record of what a rule says.
2. **Compute it with the engine's own matching.** `tpt-app-bim-qto-rules` maps kind to target (`target_for_kind`) and finds the first match (`matched_rule_index`), the same logic `waste_for` uses. A test checks against the engine's real output: for every measurement with a rule, the gross-to-net ratio equals one plus that rule's waste.
3. **Export two trailing columns.** `rule_code` and `rule_note` come from the rule at `rule_index` in the takeoff's rule set. They are empty when the index is `NULL`. The columns are added at the end, so existing column positions do not change. The same two columns appear in the XLSX file.
4. **Migration 011** adds the nullable column to `measurements` in Postgres. The SQLite schema has the column, and an existing local database gets it added in place on open (ADR 0019).
5. **Old takeoffs** have `NULL` and export empty columns. Nothing is recomputed.

## Consequences

- The export contract gains two columns at the end (see `docs/api/README.md`). Consumers that read by position for the first eight columns are unaffected. Consumers that check the exact header line must accept the new header.
- The rule set must stay readable for old exports. A takeoff points at its rule set, which is never deleted (there is no delete route), so the index stays valid. If a rule set were ever edited in place, an old takeoff's index could name a different rule. Rule sets are updated with `PUT`, so this is possible today. Recommendation: keep a rule set's `rules` order stable once a takeoff uses it, or copy the set on change. Not yet enforced; a follow-up.
- A quantity can name only one rule. Where two rules could both match an element, the engine's first-match order decides, and the export shows that rule.

## Alternatives considered

- **Store the code and note text on each measurement.** Rejected: it copies the rule's text into every row, and the copy would drift from the rule set.
- **Recompute the match at export time.** Rejected: it needs the neutral model, which is not kept with the takeoff.
- **Add a `rule_index` to quantities instead of measurements.** Rejected: ADR 0013 makes measurements the record of what the engine returned, so the match belongs there.
