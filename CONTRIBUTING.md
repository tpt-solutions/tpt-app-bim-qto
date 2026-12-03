# Contributing

## Licence policy

Every contribution is licensed **MIT OR Apache-2.0**. See [ADR 0001](docs/adr/0001-license-policy.md).

## Dependency vetting

Before a new dependency lands:

1. Check its licence on crates.io or npm and confirm it is on the allow-list in `deny.toml` (Rust) or `scripts/check-npm-licenses.sh` (npm).
2. Check that it does not pull a banned crate: `cargo tree -i openssl`, `cargo tree -i ring`, `cargo tree -i webpki-roots` must print nothing.
3. Enable only the features you need. Default features are off in the workspace.
4. Record it in [docs/deps.md](docs/deps.md) with its licence and source.
5. Run `cargo deny check` and confirm it passes.

Derive macros are not used (spec §4). Payloads use hand-written `nanojson` impls. `serde` and `serde_json` are allowed only at the neutral-model boundary (`tpt-app-bim-qto-api::ingest`, ADR 0012). Do not use them anywhere else.

## SPDX headers

Every `.rs` file under `crates/` and `apps/` starts with this line in its first two lines:

```rust
// SPDX-License-Identifier: MIT OR Apache-2.0
```

`./scripts/check-spdx-headers.sh` enforces it for Rust. JavaScript files under `apps/tpt-app-bim-qto-web/` carry the same header on line 1, by convention.

## Before you push

```sh
cargo fmt --all
cargo clippy --all-targets --all-features -- -D warnings
cargo test --workspace --all-features
cargo deny check
./scripts/check-spdx-headers.sh
./scripts/check-workspace-members.sh
./scripts/check-boundary.sh
```

A new crate goes into the root `Cargo.toml` `[workspace] members` list. `check-workspace-members.sh` fails if you forget.

## Boundary rule

Do not add measurement, classification, geometry or quantity algorithms here. Put them in `tpt-construction` and depend on them. Do not add rates, prices or currency fields to any payload, table or export.

## Architecture decisions

Record a decision in `docs/adr/` using [0000-template.md](docs/adr/0000-template.md). Number it with the next free number.
