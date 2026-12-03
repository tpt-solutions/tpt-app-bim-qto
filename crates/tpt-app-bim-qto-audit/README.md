# tpt-app-bim-qto-audit

Audit events for quantities in tpt-app-bim-qto. Every change to a quantity produces one event that records what changed, the old and new values, and who made the change.

Each event maps to one row of the `quantity_audit` table (spec §8, [ADR 0007](../../docs/adr/0007-2d-to-3d-override-model.md)). The kinds match that table's `CHECK` constraint, and `validate` checks the same rules before any SQL is run, so a bad event never reaches the database.

Events carry units and values only, never money (spec §1).

## What it contains

| Item | Purpose |
|---|---|
| `AuditKind` | `Created`, `Adjusted` or `Overridden`. Converts to and from the stored `event_type` string. |
| `AuditEvent` | One event: kind, quantity id, optional old value, new value, and the actor. |
| `AuditEvent::created`, `adjusted`, `overridden` | Constructors that check the invariants for each kind. |
| `AuditEvent::validate` | Checks the invariants on an event that was built by hand. |
| `AuditError` | Why an event was refused. |

## Rules

- `created` has no old value. `adjusted` and `overridden` must have one.
- `new_value` is required for every kind.
- `quantity_id` and `changed_by` must not be blank.
- Values must be finite. `NaN` and infinities are refused.
- `overridden` records a value replaced by an override, for example a 2D measurement (spec §16, ADR 0007).

## Usage

```rust
use tpt_app_bim_qto_audit::{AuditEvent, AuditKind};

// A quantity was measured at 12.5 m3, then adjusted to 13.0 m3.
let created = AuditEvent::created("q-1", 12.5, "user-42")?;
let adjusted = AuditEvent::adjusted("q-1", 12.5, 13.0, "user-42")?;

assert_eq!(created.kind, AuditKind::Created);
assert_eq!(adjusted.kind.as_db_str(), "adjusted");

// Stored values parse back to a kind. Anything the schema does not allow gives `None`.
assert_eq!(AuditKind::from_db_str("overridden"), Some(AuditKind::Overridden));
assert_eq!(AuditKind::from_db_str("deleted"), None);
# Ok::<(), tpt_app_bim_qto_audit::AuditError>(())
```

`changed_by` holds the subject of the JWT that made the change. It is taken from the token, not from the request body.

## Design notes

- **No dependencies.** The crate is std-only. It does not use `tpt-c-events`, because that crate's `DomainEvent` has no `created` or `overridden` variant. It also includes cost events, which this app must never emit.
- **Boundary.** The crate records quantity changes only. It does not interpret them.

## Testing

```sh
cargo test -p tpt-app-bim-qto-audit
```

## Licence

Dual-licensed under MIT OR Apache-2.0. See [LICENSE-MIT](../../LICENSE-MIT) and [LICENSE-APACHE](../../LICENSE-APACHE).

See [CHANGELOG.md](CHANGELOG.md) for release history.
