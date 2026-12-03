# ADR 0012: serde and serde_json only at the neutral-model boundary

Status: Accepted. Amends spec §4 ("Explicitly Banned").

## Context
Spec §4 bans `serde` and `serde_json`, citing compile-time cost. Model ingestion (spec §7, §10) must deserialize the neutral model into `tpt-c-model::Project`. That type derives `serde::Serialize` and `Deserialize`, and `tpt-c-model` depends on `serde` and `serde_derive`. Parsing JSON at runtime needs a format crate, and `serde_json` is the one tpt-construction uses. Without a decision, model ingestion cannot be built. `tpt-app-bim` already has `serde` in its tree through the same tpt-construction pins.

## Decision
- `serde` may enter this app only as a transitive dependency of `tpt-c-model`.
- `serde_json` may be a direct dependency, but only in `tpt-app-bim-qto-api::ingest`, which is the one place that turns neutral-model bytes into a `tpt-c-model::Project`.
- All other payloads stay on nanojson with hand-written impls (ADR 0011). No code outside `ingest` may call serde directly.
- The `tpt-c-model` git dependency is pinned to `ec0a478c507fcd9002b46784048402a2bad2ea7b`, the same pin as `tpt-app-bim`.
- Neutral-model input is capped at 64 MiB before parsing.

## Consequences
- `cargo tree -i serde` is no longer empty. The check in CONTRIBUTING and todo.md becomes: serde appears only under `tpt-c-model` and `tpt-app-bim-qto-api`.
- The spec amendment is recorded in spec.txt §4. It needs the spec author's agreement.
- If the engine later offers a serde-free build, this ADR should be superseded.
