# tpt-app-bim-qto

Application shell for quantity takeoff. It runs measurement rules from `tpt-construction` against neutral models from `tpt-app-bim`, and it exports quantities for `tpt-app-construction`.

- **Spec:** [spec.txt](spec.txt) (Draft v1). It is the source of truth.
- **Plan:** [todo.md](todo.md). Phases 0 to 4, weeks 1 to 16.
- **Decisions:** [docs/adr/](docs/adr/).
- **Dependencies and licences:** [docs/deps.md](docs/deps.md).

## Licence

Dual-licensed under **MIT OR Apache-2.0**. Pick whichever suits you. See [LICENSE-MIT](LICENSE-MIT) and [LICENSE-APACHE](LICENSE-APACHE).

### Dependency policy

Dependencies must be MIT, BSD-2/3, ISC, Zlib, Unicode, CC0, or dual-licensed `MIT OR Apache-2.0`. Apache-2.0 on its own is banned. This applies to the Rust tree and the npm tree. `cargo deny check` enforces it on the Rust side, and `scripts/check-npm-licenses.sh` enforces it on the npm side. See [ADR 0001](docs/adr/0001-license-policy.md).

Banned: `openssl`, `openssl-sys`, `ring`, `webpki-roots`, `sqlx`, `pdf`, and any crate with a `native-tls` feature.

## Boundary

This app holds **no domain logic** and **never emits money**. Measurement, classification, and quantity logic live in `tpt-construction`. Every quantity leaves this app with a unit and provenance. Rates and currency belong to `tpt-app-construction`.

## Layout

```
crates/
  tpt-app-bim-qto-api/      HTTP gateway (hyper, no axum; ADR 0010)
  tpt-app-bim-qto-persist/  Postgres and SQLite adapters (skeleton)
  tpt-app-bim-qto-auth/     JWT validation (skeleton)
  tpt-app-bim-qto-rules/    Measurement rule logic (skeleton)
  tpt-app-bim-qto-audit/    Audit trail (skeleton)
  tpt-app-bim-qto-wasm/     WASM bindings for the frontend (skeleton)
apps/
  tpt-app-bim-qto-server/   Unified backend binary
docs/
  adr/                      Architecture decision records
  api/                      HTTP API reference (to come)
scripts/                    Governance checks
```

## Build and check

```sh
cargo build --workspace
cargo test --workspace
cargo fmt --all --check
cargo clippy --all-targets --all-features -- -D warnings
cargo deny check
./scripts/check-spdx-headers.sh
./scripts/check-workspace-members.sh
./scripts/check-npm-licenses.sh
./scripts/check-migrations.sh
./scripts/check-boundary.sh
./scripts/check-serde-boundary.sh
```

Run the server:

```sh
TPT_BIND_ADDR=127.0.0.1:8080 cargo run -p tpt-app-bim-qto-server
curl http://127.0.0.1:8080/health   # {"status":"ok"}
```

Environment:

| Variable | Default | Meaning |
|---|---|---|
| `TPT_BIND_ADDR` | `127.0.0.1:8080` | Listen address |
| `TPT_SHUTDOWN_GRACE_SECS` | `25` | Drain window after SIGTERM |
| `TPT_JWT_SECRET` | unset | HS256 shared secret, at least 32 bytes. Unset means protected routes return 401. |
| `TPT_JWT_ISSUER` | unset | If set, tokens must carry this `iss` |
| `TPT_JWT_AUDIENCE` | unset | If set, tokens must carry this `aud` |

`GET /api/v1/me` returns `{"sub","tenant_id"}` for a valid `Authorization: Bearer` token.

## Status

Phase 0 (repo and governance) is in place. Phase 1 has the crate skeletons, `/health`, the authenticated `/api/v1/me`, the JWT validator, the SigV4 signer, the QuantityResponse payloads and migrations 001 to 008. Postgres-backed tests and project routes are not written yet. The rest of the work is tracked in [todo.md](todo.md).
