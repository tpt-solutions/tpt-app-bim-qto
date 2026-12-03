# ADR 0011: nanojson without the derive feature

Status: Accepted. This is a deviation from the spec §7 example, which uses `#[derive(Serialize, Deserialize)]`.

## Context
`nanojson` (MIT) has a `derive` feature on by default. It pulls in `nanojson-derive`, a proc-macro crate. Spec §4 says "zero-dep, no proc-macros", and spec §7 shows derive syntax. `tpt-app-bim` turned derive off (its ADR 0003).

## Decision
Use `nanojson` with `default-features = false, features = ["std"]`. Write `Serialize` and `Deserialize` impls by hand for payload types. Use blanket impls for `String`, `BTreeMap<String, V>` and primitives where they fit, as the api crate does for the error envelope and the health body.

## Consequences
- No proc-macros in the tree, so the build is smaller and the licence surface is smaller.
- Payload impls are longer to write. Round-trip tests for every payload type are required (todo.md, Phase 1).
