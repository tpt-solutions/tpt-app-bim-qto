# tpt-app-bim-qto

Application shell for quantity takeoff. It runs measurement rules from `tpt-construction` against neutral models from `tpt-app-bim`, and it exports quantities for `tpt-app-construction`.

- **Spec:** [spec.txt](spec.txt) (Draft v1). It is the source of truth.
- **Plan:** [todo.md](todo.md). Phases 0 to 4, weeks 1 to 16.
- **Decisions:** [docs/adr/](docs/adr/). Index below.
- **Dependencies and licences:** [docs/deps.md](docs/deps.md).
- **Developer setup:** [docs/dev-setup.md](docs/dev-setup.md).
- **Operator runbook:** [docs/runbook.md](docs/runbook.md) (deploy, migrate, JWT rotation, restore).
- **HTTP API:** [docs/api/README.md](docs/api/README.md).
- **Rule templates:** [docs/rule-templates/](docs/rule-templates/).

## Architecture decisions

| ADR | Decision | Status |
|---|---|---|
| [0001](docs/adr/0001-license-policy.md) | License policy: dual MIT OR Apache-2.0, no Apache-2.0-only deps | Accepted |
| [0002](docs/adr/0002-pdf-rendering-strategy.md) | PDF rendering strategy | Accepted (conditional) |
| [0003](docs/adr/0003-jwt-backend.md) | JWT backend: in-house HS256 | Accepted |
| [0004](docs/adr/0004-s3-client-sigv4.md) | S3 client: in-house SigV4 over hyper | Accepted |
| [0005](docs/adr/0005-frontend-stack.md) | Frontend stack: SolidJS and Vite | Accepted |
| [0006](docs/adr/0006-multi-tenancy-postgres-rls.md) | Multi-tenancy via Postgres Row-Level Security | Accepted |
| [0007](docs/adr/0007-2d-to-3d-override-model.md) | 2D to 3D override model | Accepted |
| [0008](docs/adr/0008-measurement-rule-encoding.md) | Measurement rule encoding | Accepted |
| [0009](docs/adr/0009-tpt-pdf-adoption.md) | tpt-pdf adoption (fork and pin) | Accepted |
| [0010](docs/adr/0010-http-stack-hyper-not-axum.md) | HTTP stack: hyper, not axum | Accepted |
| [0011](docs/adr/0011-nanojson-without-derive.md) | nanojson without derive | Accepted |
| [0012](docs/adr/0012-serde-for-neutral-model-only.md) | serde only at the neutral-model boundary | Accepted |
| [0013](docs/adr/0013-measurements-as-stored-rows.md) | Measurements as stored rows | Accepted |
| [0014](docs/adr/0014-takeoff-execution.md) | Takeoff execution: inline with a recovery sweep | Accepted |
| [0015](docs/adr/0015-takeoff-progress-polling.md) | Takeoff progress by polling | Accepted |
| [0016](docs/adr/0016-export-writers.md) | Export writers for CSV and XLSX | Accepted |
| [0017](docs/adr/0017-edge-sqlite-and-crdt-sync.md) | Edge store (SQLite) and CRDT sync of overrides | Accepted |
| [0018](docs/adr/0018-3d-viewer-webgl-three.md) | 3D viewer: WebGL with three.js | Accepted |
| [0019](docs/adr/0019-local-single-user-default.md) | Local single-user mode is the default; S3 and Postgres optional | Accepted |
| [0020](docs/adr/0020-rule-format-code-and-note.md) | Rule format: optional `code` and `note`; our own templates | Accepted |

ADR 0000 is the template for new records.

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
  tpt-app-bim-qto-persist/  Postgres, SQLite and S3 adapters, edge sync
  tpt-app-bim-qto-auth/     JWT validation (HS256)
  tpt-app-bim-qto-rules/    Measurement rule sets and takeoff runner
  tpt-app-bim-qto-audit/    Audit events for quantity changes
  tpt-app-bim-qto-wasm/     WASM bindings for the rule validator
apps/
  tpt-app-bim-qto-server/   Unified backend binary
  tpt-app-bim-qto-web/      SolidJS frontend (Vite, plain JavaScript)
docs/
  adr/                      Architecture decision records
  api/                      HTTP API reference
  rule-templates/           Rule set templates, parsed by a test in CI
  dev-setup.md, runbook.md  Developer setup and operator runbook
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

Frontend (from `apps/tpt-app-bim-qto-web/`, Node 22 or later):

```sh
npm install
npm test          # node --test
npm run build     # vite build
npm run dev       # dev server, proxies /api and /health to 127.0.0.1:8080
```

Run the server. No database or Docker is needed: data goes to SQLite and files to disk under `./data` (ADR 0019).

```sh
cargo run -p tpt-app-bim-qto-server
curl http://127.0.0.1:8080/health   # {"status":"ok"}
```

Local mode runs as one user with no login, and it listens on loopback only. Set `TPT_JWT_SECRET` to allow another address or to use tokens.

Environment:

| Variable | Default | Meaning |
|---|---|---|
| `TPT_BIND_ADDR` | `127.0.0.1:8080` | Listen address. Local mode (no `TPT_DATABASE_URL`) refuses a non-loopback address unless `TPT_JWT_SECRET` is set. |
| `TPT_DATA_DIR` | `./data` | Local mode: SQLite at `<dir>/tpt.sqlite`, files under `<dir>/objects`. |
| `TPT_DATABASE_URL` | unset | Postgres, for multi-user deployments. Unset means local SQLite. |
| `TPT_STORE` | unset | `memory` for a throwaway in-process store. Development only. |
| `TPT_S3_ENDPOINT`, `TPT_S3_REGION`, `TPT_S3_ACCESS_KEY`, `TPT_S3_SECRET_KEY` | unset | Optional S3-compatible store. Unset means local disk. |
| `TPT_S3_EXPORT_BUCKET` | `exports` in local mode | Bucket for CSV and XLSX exports. |
| `TPT_SHUTDOWN_GRACE_SECS` | `25` | Drain window after SIGTERM |
| `TPT_JWT_SECRET` | unset | HS256 shared secret, at least 32 bytes. Unset means protected routes return 401. |
| `TPT_JWT_ISSUER` | unset | If set, tokens must carry this `iss` |
| `TPT_JWT_AUDIENCE` | unset | If set, tokens must carry this `aud` |

`GET /api/v1/me` returns `{"sub","tenant_id"}` for a valid `Authorization: Bearer` token.

## Status

Phases 0 and 1 are in place, and most of Phase 2 and Phase 3 are built. The server has the project, model, rule-set, takeoff, audit, comparison and export routes, with Postgres (RLS), SQLite and in-memory stores. The frontend has the shell, auth, project screens and the rule builder, with live validation from the WASM bindings. Edge sync covers quantity overrides only.

Still open: the standard templates for NRM2, CESMM4 and MasterFormat (they need the standards owner's content), the sync transport, the 2D and PDF/DXF pipeline, and the end-to-end run against a real Postgres and S3. The full list, with the reason for each item, is in [todo.md](todo.md).
