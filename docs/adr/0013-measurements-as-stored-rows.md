# ADR 0013: Measurements are stored rows that quantities reference

Status: Accepted.

## Context
Phase 3 requires that every quantity traces to a measurement and a rule (todo.md, audit trail).
Until now `quantities.measurement_id` was a fresh UUID with no row behind it, so the link
could not be followed. The engine (`tpt-c-quantities`) produces one raw result per element. Quantities
are what the app reports, and they will later be overridden from 2D measurements (ADR 0007).
An override must not rewrite the measurement it came from.

## Decision
- A `measurements` table (migration 010) holds one row per engine result: element, classification,
  value, unit, and the `rule_id` of the rule set that produced it. It is tenant-scoped under RLS.
- Each `quantities` row references its measurement through a foreign key. Today the reported
  quantity equals the measured value. Overrides will change the quantity and write `quantity_audit`
  rows, and leave the measurement alone.
- `insert_quantities` writes the measurement and the quantity in one transaction, so there are
  no orphan quantities.
- The takeoff detail response lists its measurements next to its quantities.

## Consequences
- A quantity can be traced: quantity → measurement → rule set. A round-trip test checks this.
- Storage roughly doubles for quantity rows. This is accepted for traceability and audit.
- Existing databases have no quantities that need migrating, since no takeoff has run in production.
