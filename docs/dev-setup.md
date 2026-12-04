# Developer setup

Audience: an engineer who has never built this repo and needs to run it on Windows, macOS or Linux.

## Prerequisites

| Tool | Version | Why |
|---|---|---|
| Rust (stable) | pinned by `rust-toolchain.toml`; MSRV 1.89 | Backend and WASM |
| `cargo-deny` | 0.20 or later | Licence and ban gates |
| `cargo-audit` | any recent | Advisory gate |
| Node.js | 22 or later | Frontend build and tests |
| Bash | any | Governance scripts in `scripts/` |
| `psql` and PostgreSQL 14 or later | optional | Migration and RLS tests against a real database |
| Docker | optional | Building the server image |

## Sibling checkout

The Rust crates `tpt-c-model` and `tpt-c-quantities` are git dependencies on `tpt-solutions/tpt-construction`, pinned to `ec0a478` in the root `Cargo.toml`. Cargo fetches them, so no sibling checkout is needed for a normal build. Changing the pin is a deliberate change, reviewed with the licence gate (ADR 0001).

## Build and test

From the repo root:

```sh
cargo build --workspace
cargo test --workspace --all-features
cargo fmt --all --check
cargo clippy --all-targets --all-features -- -D warnings
cargo deny check licenses bans
cargo audit
```

Governance checks, all of which run in CI:

```sh
./scripts/check-spdx-headers.sh
./scripts/check-workspace-members.sh
./scripts/check-npm-licenses.sh
./scripts/check-migrations.sh
./scripts/check-boundary.sh
./scripts/check-serde-boundary.sh
```

### Database tests

The Postgres and RLS tests run only when `TPT_TEST_DATABASE_URL` is set. Without it they are skipped, so the default `cargo test` does not need a database. Connect as a role that does **not** own the tables and is not a superuser. RLS does not apply to owners or superusers, so a superuser connection makes the isolation tests meaningless.

```sh
export TPT_TEST_DATABASE_URL=postgres://tpt_app:...@localhost:5432/tpt_test
./scripts/check-migrations.sh   # applies migrations 001 to 010 in order with ON_ERROR_STOP
cargo test --workspace --all-features
```

### Frontend

```sh
cd apps/tpt-app-bim-qto-web
npm ci
npm test          # node --test, no browser needed
npm run build     # vite build to dist/
npm run dev       # dev server
```

The frontend is plain JavaScript with JSDoc (ADR 0005). Do not add TypeScript; it is Apache-2.0 only and fails the npm licence gate.

### WASM bindings

```sh
rustup target add wasm32-unknown-unknown
cargo build -p tpt-app-bim-qto-wasm --target wasm32-unknown-unknown --release
```

## Run the server locally

The default is local single-user mode (ADR 0019). It needs no database service and no Docker. Data is SQLite under `./data`, and files are on local disk under `./data/objects`.

```sh
cargo run -p tpt-app-bim-qto-server
curl http://127.0.0.1:8080/health     # {"status":"ok"}
```

To keep the data in memory for a throwaway run, set `TPT_STORE=memory`. To use Postgres and S3, set `TPT_DATABASE_URL` and the `TPT_S3_*` variables instead. Environment variables are listed in the [README](../README.md#environment) and in the header comment of `apps/tpt-app-bim-qto-server/src/main.rs`.

To make protected routes work locally, set `TPT_JWT_SECRET` to a value of at least 32 bytes. Tokens are HS256 and must carry `sub`, `tenant_id`, `exp` and `iss`. Issuer choice is still open (ADR 0003).

## Rule templates

Templates live in `docs/rule-templates/` as named API documents (`{"name","standard","rules"}`). `crates/tpt-app-bim-qto-rules/tests/templates.rs` parses every file, so `cargo test` fails if a template drifts from the schema (ADR 0008).

## Adding a dependency

1. Check the licence on crates.io and in the crate's own `Cargo.toml`.
2. Add it to `docs/deps.md` with the licence and source.
3. Run `cargo deny check licenses bans` and `cargo audit`.
4. If it is a Rust crate that carries `serde`, `serde_json` or a banned crate, read ADR 0012 and the boundary scripts before you add it.

## SPDX headers

Every new `.rs` file starts with `// SPDX-License-Identifier: MIT OR Apache-2.0`. `scripts/check-spdx-headers.sh` checks `.rs` files only. The spec asks for `.ts` and `.tsx` too, and the frontend is plain `.js`, so those files are not checked by any script yet.
