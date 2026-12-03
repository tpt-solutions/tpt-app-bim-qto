# ADR 0017: Edge store (SQLite) and CRDT sync of quantity overrides

Status: Accepted (2026-12-04). Transport to the server is not built yet (see Consequences).

## Context

Spec §8 and §16 scope the edge: a field device needs a local store with the same schema as
Postgres, and quantity edits made offline must merge with the server and with other devices
without a central coordinator. The sibling `tpt-c-sync` crate provides last-writer-wins (LWW)
registers, grow-only sets, and observed-remove sets, and a `Replica` type with a pending queue.

Checked against the pinned sibling revision `ec0a478`:

- `Replica::merge_remote` is private. A device cannot apply a delta it received from another
  device through `Replica`. Making it public is a change to `tpt-construction`, which this app
  does not own and does not pin to a new revision.
- `LwwRegister` (`value`, `ts`, `new`, `merge`) and `LwwTimestamp` are public. Their merge rule
  is the one the spec needs, so this app keeps its own register map built from those types.
- `SyncOp` derives serde. Encoding it needs `serde_json`, which the serde boundary (ADR 0012)
  allows only in the ingest module. The delta format below therefore does not use serde.
- `rusqlite` with the `bundled` feature builds here (SQLite 3.50.2, MSVC). Its licence tree
  passes `cargo deny check licenses bans`. The bundled SQLite source is public domain.

## Decision

### Local store

- `tpt-app-bim-qto-persist::sqlite::SqliteRepo` implements the gateway's `Repo` trait with the
  same tables and columns as migrations 001 to 010. It has no RLS. Every query filters on
  `tenant_id`.
- The shared conformance suite (`crates/tpt-app-bim-qto-persist/tests/sqlite.rs`) runs the same
  scenarios against `InMemoryRepo` and `SqliteRepo`. Both pass.
- Writes use `BEGIN IMMEDIATE`, so two writers cannot pick the same model version.

### What syncs

Only quantity overrides sync: one LWW register per quantity id, holding the overriding value.
Model-derived quantities are not edited on devices. This keeps the merge small and matches the
2D to 3D override model (ADR 0007), where an override is an audited event.

### Merge rule

- Each register carries `LwwTimestamp { counter, actor }`. The counter is a Lamport clock: each
  local write sets `counter = max(seen counters) + 1`, and each applied remote op raises the
  clock to its counter.
- The register with the greater timestamp wins. Ties are broken by actor, so the result is the
  same on every device regardless of the order deltas arrive.
- Merging is commutative, associative and idempotent. Applying the same delta twice changes
  nothing.
- Known limit: LWW follows Lamport order, not wall-clock order. A later real-time edit on a
  device with a low clock can lose to an earlier edit on a device with a high clock. Field
  a merge discards the losing register. The only record of both values is the server's
  `overridden` audit row, which is not built yet (see Consequences). Until it is, a losing
  edit leaves no trace.

### Delta format (version 1)

Plain text, UTF-8, LF line endings:

```
tpt-delta v1
put <key-hex> <counter> <actor-hex> <value-bits-hex>
put ...
```

- `key-hex` and `actor-hex` are the UTF-8 bytes of the string in lower-case hex. This avoids
  escaping.
- `value-bits-hex` is `f64::to_bits` in 16 lower-case hex digits, so the value round-trips
  exactly.
- The header must match exactly. Unknown verbs, bad hex, non-finite values, empty keys and
  empty actors reject the whole delta. Nothing is applied from a rejected delta.

### Engine API (`tpt-app-bim-qto-persist::edge_sync`)

- `EdgeQuantities::set(quantity_id, value)` writes locally and queues an op.
- `EdgeQuantities::take_delta()` is the push side: it encodes and clears the queue.
- `EdgeQuantities::apply_delta(text)` is the pull side: it parses the whole delta, then merges.
- `EdgeQuantities::get` reads the current value.

## Consequences

- Built now: the SQLite store and its conformance tests; the sync engine with delta encoding,
  decoding, LWW merge, and conflict tests (concurrent edits, offline queues, out-of-order and
  duplicated delivery).
- Not built: the HTTP push and pull routes on the server, the device sign-in and token refresh,
  and the server side that turns an applied override into a `quantity_audit` row with
  `event_type = 'overridden'`. Each of these needs its own change. The server route will take
  the same delta text, so the format is settled first.
- The sibling `tpt-c-sync` `Replica` is not used. If `tpt-construction` later makes
  `merge_remote` public at a pinned revision, the local register map can move onto `Replica`
  without changing the wire format.
- The format is versioned by its header. A change to the format needs a new header and an ADR
  update.
