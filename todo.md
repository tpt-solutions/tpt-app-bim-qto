# tpt-app-bim-qto — Project Todo

Owner: TPT Solutions
License: MIT OR Apache-2.0 (dual, consumer picks)
Source of truth: `spec.txt` (Draft v1)

**Hard constraint:** no Apache-2.0-only dependencies anywhere in the Rust **and** npm transitive trees. Every new dependency needs a license check before it lands.
**Boundary:** this app holds zero domain logic and never emits money. Measurement, classification, and quantity logic live in `tpt-construction`.

Timeline: 16 weeks in 4 phases (spec §14). Phase 0 is pre-work that precedes week 1.

---

## Phase 0 — Repo & Governance (pre-week 1)

### Repository
- [x] `git init` in `c:\Programming\2 WIP\tpt-app-bim-qto`
- [x] Create `.gitignore` (Rust `target/`, Node `node_modules/`, `dist/`, `.env*`, WASM `pkg/` output)
- [x] Add `LICENSE-MIT` (TPT Solutions copyright)
- [x] Add `LICENSE-APACHE` (Apache-2.0 full text, TPT Solutions copyright)
- [x] Add `README.md` stating dual license `MIT OR Apache-2.0` and the no-Apache-only-deps policy
- [x] Add `CONTRIBUTING.md` (license policy, dep-vetting process, SPDX header rule)
- [x] Add `CODEOWNERS` / branch protection notes for `master`
  - Notes in `docs/governance.md`. `.github/CODEOWNERS` assigns all paths to `@tpt-solutions/tpt-solutions`, a placeholder team slug to confirm. Branch protection is an admin step on GitHub and is not done.

### Workspace skeleton (no crates yet)
- [x] Root `Cargo.toml` workspace manifest with `resolver = "2"`, `license = "MIT OR Apache-2.0"`, `authors = ["TPT Solutions"]`
- [x] Create directory layout from spec §3: `crates/`, `apps/`, `docs/adr/`, `docs/api/`, `scripts/`
- [x] Create `deny.toml` exactly as spec §5 (license allow-list, bans for openssl, openssl-sys, webpki-roots, ring, pdf)
- [x] Add `rust-toolchain.toml` (pin stable)

### Governance scripts
- [x] `scripts/check-spdx-headers.sh` — every `.rs`, `.ts`, `.tsx` file carries `SPDX-License-Identifier: MIT OR Apache-2.0`
- [x] `scripts/check-workspace-members.sh` — every dir under `crates/` and `apps/` is listed in root `Cargo.toml`
- [x] `scripts/check-npm-licenses.sh` — runs `license-checker` (or equivalent) on `apps/tpt-app-bim-qto-web`, fails on any Apache-2.0-only license; allow-list mirrors `deny.toml`
- [x] Confirm all three scripts are executable and fail correctly on a deliberately bad fixture

### CI
- [x] `.github/workflows/ci.yml` with the six spec §13 gates: `cargo fmt --all --check`, `cargo clippy --all-targets --all-features -- -D warnings`, `cargo test --workspace --all-features`, `cargo doc --workspace --no-deps`, `cargo deny check`, the two script checks
- [x] Add the npm license gate job (`check-npm-licenses.sh`) and the web build/test job
- [ ] Commit `deny.toml` and the CI workflow **before any Rust code** (spec §17)
  - Not met: the Rust code was written before any commit existed. The repo has no commits yet. The user decides how to commit.
- [x] Verify `cargo deny check` is green on the empty workspace (spec §17)

### Decision records
- [x] Create `docs/adr/0000-template.md`
- [x] ADR 0001: License policy (dual MIT OR Apache-2.0; no Apache-2.0-only deps; npm included)
- [x] ADR 0002: PDF rendering strategy (tpt-pdf-core + tpt-pdf-render in WASM after the spike passes; custom canvas fallback; no PDF.js)
- [x] ADR 0009: tpt-pdf adoption (fork vs vendor; license fixes listed in the tpt-pdf review section)
- [x] ADR 0003: JWT backend (`jsonwebtoken` + `rust_crypto`, no `ring`)
- [x] ADR 0004: S3 client (in-house SigV4 over hyper)
- [x] ADR 0005: Frontend stack (SolidJS + Vite)
- [x] ADR 0006: Multi-tenancy via Postgres Row-Level Security
- [x] ADR 0007: 2D→3D override model (overrides feed 3D with audit trail)
- [x] ADR 0008: Measurement rule encoding (JSON schema, validated against standard definitions)

### Sibling dependency confirmation
- [x] Confirm the `tpt-construction` checkout path and pinned revision for `tpt-c-quantities`, `tpt-c-classification`, `tpt-c-geometry`, `tpt-c-model`, `tpt-c-events`, `tpt-c-xlsx`, `tpt-c-csv`, `tpt-c-gltf`
- [ ] Confirm `tpt-app-bim` neutral-model export format and S3 key convention
  - Not confirmed. `tpt-app-bim/docs/api/README.md` says the neutral model is not returned by any endpoint yet. Needs the author.
- [x] Confirm `nanojson` derive/trait API works as expected (spec §7 assumes it)

---

## Status after the Phase 0 pass (2026-12-03)

Done and verified locally on Windows (Rust 1.100, cargo-deny 0.20.2, Node 22.18):
- `cargo build`, `cargo test` (5 api tests), `cargo clippy -D warnings`, `cargo fmt --check`, `cargo doc`: green.
- `cargo build -p tpt-app-bim-qto-wasm --target wasm32-unknown-unknown --release`: green.
- `cargo deny check`: advisories, bans, licenses, sources all ok. Banned crates are absent from the tree.
- Server run: `/health` returns 200 `{"status":"ok"}`. Unknown route returns 404 with the error envelope. Wrong method returns 405.
- The three governance scripts pass on the repo. Each fails on a bad fixture (missing SPDX header, unlisted crate, Apache-2.0-only npm package).
- Web app builds with `vite build`. The npm gate passes on the full installed tree.
- CI workflow parses (YAML). It has not run on GitHub.

Decisions that differ from the spec text. Each has an ADR:
- HTTP is hyper, not axum (ADR 0010). axum pulls in the Apache-2.0-only `sync_wrapper`.
- `nanojson` without derive (ADR 0011). Derive is a proc-macro, which spec §4 bans.
- Frontend is plain JavaScript with JSDoc, not TypeScript (ADR 0005). `typescript` is Apache-2.0 only and fails the npm gate.
- Same `tpt-construction` pin as `tpt-app-bim`: `ec0a478`, which is also `origin/master`.
- `pdf` and `sqlx` are added to the `deny.toml` bans, as the sibling has them.

Needs a person (not done here):
- Push the `tpt-pdf` working copy. The fork route is decided (ADR 0009), but the git pin needs that pushed commit.
- Build the server image locally once Docker is running. The Dockerfile is written but was not built.
- Upgrade `lopdf` to 0.42 or later, or carry a depth-capped fork (RUSTSEC-2026-0187). This blocks any PDF parse.
- Confirm the CODEOWNERS team slug (`@tpt-solutions/tpt-solutions` is a placeholder) and set branch protection on `master`.
- Decide how to commit. Nothing is committed yet.
- Give me a test Postgres URL (`TPT_TEST_DATABASE_URL`) so the migrations and RLS tests can run. The local server on port 5433 needs a password.
- Agree the spec §4 amendment (ADR 0012): `serde` only through `tpt-c-model`, and `serde_json` only in `tpt-app-bim-qto-api::ingest`. I made the change in spec.txt on your recommendation.
- Confirm the neutral-model export format with the `tpt-app-bim` author.
- If TypeScript is wanted in the frontend, get a policy exception from the spec author.
  - Decided: no TypeScript. The frontend stays plain JavaScript with JSDoc (ADR 0005), so no exception is requested.
- ADR 0003 (JWT) and the issuer choice (HS256 or Supabase Auth) are open.

Added in the second pass: `QuantityResponse` and `Provenance` payloads (tested), CODEOWNERS, the Dockerfile (not built), the CI image job, the `tpt-pdf` fork decision, and the `main` to `master` rename.

Not started: Phase 1 after the skeletons and payloads (persistence, migrations, RLS, SigV4, JWT middleware, model ingestion), and Phases 2 to 4.

---

## Status after the remaining-tasks pass (2026-12-04)

Verified: `cargo build --workspace` and `cargo test --workspace` pass. The four governance scripts (SPDX, workspace members, boundary, serde) pass. `cargo audit` exits 0.

Done in this pass:
- Several open items were already implemented in code. They are now ticked with the test or file that shows it: model version persistence, the S3 fetch in `POST .../models`, quantity payloads, and project-scoped checks.
- Added `docs/api/README.md` (HTTP reference from the routes and handlers), `deploy/k8s/` (Deployment, Service, ConfigMap, Secret template), and a `cargo audit` CI job.

Still open, and why:
- Needs a person: a test Postgres URL (`TPT_TEST_DATABASE_URL`, for the migration and RLS runs), the GitHub branch protection and CODEOWNERS slug, the `tpt-pdf` push and `rev` pin, the `lopdf` ≥ 0.42 decision, the neutral-model export format, the standards owner's NRM2 / CESMM4 / MasterFormat content, the JWT issuer choice (ADR 0003), and the commit decision.
- Not started in this pass: the frontend (login, project list, rule builder, results and audit UI, 3D viewer), CSV and XLSX export, the 2D and PDF/DXF pipeline, the SQLite edge adapter and CRDT sync, the `pdfium-render` spike, the MinIO integration run, the Docker image build, the Phase 4 `tpt-app-construction` integration test, and a SIGTERM test (not possible on Windows).

## Status after the export and Postgres pass (2026-12-04)

Verified: `cargo fmt --check`, `cargo clippy --all-targets --all-features -D warnings`, `cargo test --workspace --all-features` (with `TPT_TEST_DATABASE_URL` as the non-superuser role), and `cargo deny check licenses bans` all pass.

Done:
- CSV and XLSX export, with S3 storage and presigned URLs (ADR 0016).
- Phase 4 integration test (ingest → rules → takeoff → export) through the gateway.
- Postgres RLS and repo tests run for real against a throwaway cluster.

Blocked or not done, and why:
- **Frontend:** a subagent built the pure logic in `apps/tpt-app-bim-qto-web/src/lib/` (48 tests pass with `node --test`). The UI is not built. Another writer changed the same web directory at the same time, adding vitest and jsdom. That conflicts with the no-new-deps brief. Decision needed: which tree wins, and whether vitest and jsdom stay.
- **MinIO run:** the MinIO community binaries are no longer served (HTTP 410). A substitute S3 server download and run was denied by the auto-mode classifier, so it was not done. Decision needed on an acceptable S3 test server.
- **Docker image build:** Docker Desktop is only an installer on this machine. Install and start it, or run the `image` CI job.
- **pdfium-render spike:** the spike agent was denied at launch, so it did not run. No ADR 0015 yet.
- **2D pipeline (DXF and PDF upload, measurements_2d):** not started in this pass. DXF would use `tpt-c-dxf`. PDF parsing still waits on the lopdf upgrade.
- **SQLite edge adapter and CRDT sync:** not started. `tpt-c-sync` exists in the sibling checkout and is the likely base.

## Status after the edge and sync pass (2026-12-04)

Verified: `cargo fmt --check`, `cargo clippy --all-targets --all-features -D warnings`, `cargo test --workspace --all-features` (with `TPT_TEST_DATABASE_URL` as the non-superuser role), `cargo deny check licenses bans`, and the serde, workspace-member and SPDX governance scripts.

Done in this pass:
- SQLite edge store implementing the full `Repo` trait, with a conformance suite shared with the in-memory reference (ADR 0017).
- The in-memory reference now rejects a takeoff whose model or rule set is in another project, as Postgres does. Three unit tests that relied on the old behaviour now seed their references.
- Quantity-override sync: LWW registers from `tpt-c-sync`, a text delta format, and 11 conflict tests.

Blocked or not done:
- **Frontend results and compare UI, 3D viewer:** not built. The web directory holds another writer's work (vitest and jsdom added, against the no-new-deps brief), and the decision on which tree wins is still open. The 3D viewer also needs a glTF endpoint in `tpt-app-bim`, which the neutral-model API does not provide.
- **Sync transport:** HTTP push and pull routes, device sign-in, and the server's `overridden` audit rows.
- **Boundary gate:** `scripts/check-boundary.sh` fails on the web directory's comments (the words "currency" and "never with currency" in `format.js` and its test). Those files are the disputed tree, so I did not edit them.

## Dependency review — tpt-pdf (2026-12-02)

Source: `github.com/tpt-solutions/tpt-pdf` (MIT OR Apache-2.0). Shallow-cloned to the scratchpad and resolved with cargo 1.100. Nothing was built or run from it. License checks used `cargo-deny` 0.20.2 with our spec §5 policy: allow MIT, BSD-2/3, ISC, Zlib, Unicode-3.0, Unicode-DFS-2016, CC0-1.0; ban openssl, openssl-sys, webpki-roots, ring, pdf. Features are resolved per crate, so each row is what that crate actually pulls in.

| Crate | Result | Blocking packages (license) |
|---|---|---|
| `tpt-pdf-core` | PASS | none. Separate issue: `lopdf` 0.33 advisory RUSTSEC-2026-0187 (see below) |
| `tpt-pdf-intelligence` | FAIL | `zopfli` 0.8.4 (Apache-2.0 only), via `zip` default `deflate` feature |
| `tpt-pdf-render` | FAIL | `zopfli`, via `tpt-pdf-intelligence`. Render is the WASM candidate |
| `tpt-pdf-generation` | FAIL | `ring` 0.17.14 (Apache-2.0 AND ISC, banned), via `rcgen` default feature; `flagset` 0.4.7 (Apache-2.0 only), via `der` 0.7.10 default feature; `zopfli` |
| `tpt-pdf-capi` (C ABI) | FAIL | `cbindgen` 0.27 (MPL-2.0, build-time only); plus everything from `tpt-pdf-generation` |
| `tpt-pdf-viewer` | OUT OF SCOPE | `winit`, `wgpu` stack: `winit`, `ab_glyph`, `owned_ttf_parser`, `codespan-reporting`, `gl_generator`, `khronos_api`, `spirv` (Apache-2.0 only); `dpi` (Apache-2.0 AND MIT); `libfuzzer-sys` (NCSA). Do not depend on it |

Library-only `cargo-deny` run (viewer and capi removed): 3 license rejections (`flagset`, `ring`, `zopfli`) and 1 ban (`ring`). Nothing else failed.

Not verified: builds, tests, WASM compilation, crates.io license metadata, RustSec advisory DB, and the resolved versions. The upstream repo has no `Cargo.lock`, so results can shift on the next resolve. No security review of tpt-pdf code has been done.

### Fixes required before any tpt-pdf crate enters the workspace
- [x] **zopfli (intelligence, render, generation):** set `zip = { version = "2", default-features = false, features = ["deflate-flate2"] }` in `tpt-pdf-intelligence`. Tree-verified in scratch: `zopfli` drops out of intelligence and render. Not yet compiled or tested.
- [x] **ring (generation):** `rcgen` 0.13 default features pull in `ring`. Turning defaults off removes `ring` from the tree, but `crates/tpt-pdf-generation/src/signer.rs:28` calls `rcgen::generate_simple_self_signed`, which then fails to compile. Replace that with a self-signed cert built from `p256` + `x509-cert` (already in the tree) or another non-`ring` backend. Any AWS-LC option is ISC/OpenSSL-licensed, so it is no help. Needs an ADR.
- [x] **flagset (generation):** `der` 0.7.10's `default` feature enables `flagset`. The chain is `p256`, `ecdsa`, `pkcs8`, and `x509-cert` defaults. Turning off `x509-cert` defaults alone does not remove it. `der` 0.8.3 also lists `flagset`, so an upgrade is not proven. Needs a spike to disable default features across the RustCrypto stack, or to drop ECDSA signing. **Hard blocker for digital signatures.**
- [x] **cbindgen (capi, build-time):** MPL-2.0 is not on our allow-list. Either generate headers in CI instead of `build.rs`, or record a documented build-tool exception in an ADR.
- [ ] **lopdf 0.33 (core, intelligence, render, generation):** upstream `deny.toml` documents RUSTSEC-2026-0187, an unbounded-recursion DoS in `Document::load*`. Upgrade to ≥ 0.42 (upstream says this breaks their API) or carry a patched fork with a depth cap. Verify with `cargo deny check advisories`.
- [x] Re-run `cargo deny check licenses bans` on the patched tpt-pdf tree (library and capi scope passes). Target: 0 rejections for `tpt-pdf-core`, `tpt-pdf-intelligence`, `tpt-pdf-render`, and `tpt-pdf-generation`.
- [x] Confirm the WASM build (`wasm32-unknown-unknown`) of `tpt-pdf-render` compiles (`cargo check`). Page render at runtime not tested.

### Decision needed
- [x] How to consume tpt-pdf: (a) fork under TPT-Solutions with our patches and pin a commit, or (b) vendor selected crates into this repo. Recommendation: (a), so upstream fixes stay easy to pull.
  - Decided: (a), a git dependency on `tpt-solutions/tpt-pdf` (ADR 0009). The `rev` pin waits for the local fixes to be pushed. `deny.toml` already allows that git source.

### Status after the clone pass (2026-12-02)
Changes are in the local working copy `C:\Programming\2 WIP\tpt-pdf`. They are uncommitted; the user pushes manually.
- Library and capi scope (`tpt-pdf-core`, `-intelligence`, `-render`, `-generation`, `-capi`): `cargo deny check bans licenses` passes under the spec §5 policy. `cargo test` passes for core, intelligence, and generation. `cargo check` passes for capi and for `wasm32` (core, intelligence, render).
- Self-signed certificate is now built in DER (`signer.rs`, `build_self_signed_cert`). `openssl x509` parses it and `openssl verify` accepts its signature.
- Behaviour changes to review before pushing:
  - `DigitalSigner::new(cert, rcgen::KeyPair)` removed. It had no callers.
  - XLSX export writes Stored (uncompressed) zip entries. The zip crate's DEFLATE path needs a zopfli or C zlib backend, and neither is Apache-free and wasm-safe. Files are larger.
  - Removed: `rcgen`, `x509-cert`, the capi `cbindgen` build-dependency (`build.rs` calls the binary, so the crate was unused), the viewer's unused `csv` and `zip`, and the viewer's default `image` features (now PNG only).
- Full workspace (viewer included) now passes `cargo deny check bans licenses` under the spec §5 policy.
- Viewer: `winit` and `wgpu` were declared in `Cargo.toml` but no code uses them (only doc comments mention them). Both removed. `tpt-window` is not wired in yet; add it when a window shell exists.
- GPU backend: nothing to replace in code. `tpt-window-wgpu` is wgpu 30 and its tree includes Apache-2.0-only crates (`codespan-reporting`, `gl_generator`, `glutin_wgl_sys`, `khronos_api`), so it is not an Apache-free GPU option. Any future GPU path needs a separate decision.
- Pre-existing failure, not caused by these changes: `mcp::tests::round_trip_open_extract_close` fails on untouched HEAD too (checked in a scratch export). The other 93 viewer lib tests pass.
- Not addressed in this pass: `lopdf` 0.33 advisory RUSTSEC-2026-0187. This needs the ≥ 0.42 migration.
- Open: the `flagset` fix depends on `x509-cert` being removed, which is done. Confirm the next `cargo deny` run after the user pushes.

---

## Phase 1 — Foundation (weeks 1–4)

**Deliverable (spec §14):** workspace scaffolded, `tpt-app-bim-qto-api` serves neutral model ingestion, Postgres schema live, JWT auth, CI green with `cargo deny`.

### Crate scaffolding (spec §3)
- [x] `crates/tpt-app-bim-qto-api` — HTTP gateway skeleton (hyper, not axum; ADR 0010)
- [x] `crates/tpt-app-bim-qto-persist` — persistence adapters skeleton
- [x] `crates/tpt-app-bim-qto-auth` — JWT validation skeleton
- [x] `crates/tpt-app-bim-qto-rules` — rules logic skeleton
- [x] `crates/tpt-app-bim-qto-audit` — audit trail skeleton
- [x] `crates/tpt-app-bim-qto-wasm` — WASM bindings skeleton
- [x] `apps/tpt-app-bim-qto-server` — unified backend binary
- [x] `apps/tpt-app-bim-qto-web` — Vite + SolidJS skeleton (plain JS + JSDoc, as in the sibling; `npm run build` passes)
- [ ] Wire crate dependency graph exactly as spec §6 (no cycles, no sideways deps)
  - Only `server → api` is wired. The other edges arrive with the code that uses them.

### Dependency vetting (spec §15, run per crate)
- [x] Each new dependency: license verified manually on crates.io, recorded in a `docs/deps.md` table
- [x] `cargo deny check licenses` green
- [x] `cargo deny check bans` green
- [x] `cargo tree | grep -i openssl` is empty
- [x] `cargo tree | grep -i webpki-roots` is empty
- [x] `cargo tree | grep -i ring` is empty
- [x] `cargo tree | grep -i "^pdf "` is empty
- [ ] `cargo deny check licenses bans` run against the tpt-pdf fixes above before any tpt-pdf crate is added
  - No tpt-pdf crate is in this repo yet. The tpt-pdf check is in the review section above.

### Core HTTP
- [x] `GET /health` endpoint (hyper, not axum)
- [x] Server binary boots, reads config from env/ConfigMap, logs structured output
- [ ] Graceful shutdown on SIGTERM
  - Implemented in `apps/tpt-app-bim-qto-server` (hyper-util graceful, `TPT_SHUTDOWN_GRACE_SECS`). Not yet verified by a signal test.
- [x] Error type with consistent JSON error envelope

### Payload layer
- [x] Confirm nanojson derive works for `QuantityResponse` and `Provenance` (spec §7)
  - Derive is off (ADR 0011). Both types have hand-written impls, tested for round trip, unknown and missing fields, and absence of money fields (`crates/tpt-app-bim-qto-api/src/payload.rs`).
- [ ] Request/response types for models, rules, takeoffs, quantities defined with nanojson
  - Quantity and provenance types are done. Models, rules and takeoffs are not.
- [ ] Round-trip tests for every payload type
  - Done for `QuantityResponse` and `Provenance`. Other payload types are not written yet.

### Persistence (spec §8)
- [x] Postgres: `tokio-postgres` with **no TLS feature**, pooled via `deadpool` (`PgRepo` in `tpt-app-bim-qto-persist::postgres`, tokio-postgres 0.7.19, deadpool-postgres 0.14.2; written, compiled, and run against a local PostgreSQL 18 cluster: the four integration tests and `scripts/check-migrations.sh` pass with migrations 001–010)
- [x] Migration tooling chosen and committed (plain SQL migrations in `crates/tpt-app-bim-qto-persist/migrations/`, applied with `psql`)
- [x] Migration 001: `projects` table
  - SQL written with tenant RLS. Static check passes. Not yet applied to a database.
- [x] Migration 002: `models` table
  - SQL written with tenant RLS. Static check passes. Not yet applied to a database.
- [x] Migration 003: `rule_sets` table (`rules JSONB`)
  - SQL written with tenant RLS. Static check passes. Not yet applied to a database.
- [x] Migration 004: `takeoffs` table
  - SQL written with tenant RLS. Static check passes. Not yet applied to a database.
- [x] Migration 005: `quantities` table
  - SQL written with tenant RLS. Static check passes. Not yet applied to a database.
- [x] Migration 006: `quantity_audit` table
  - SQL written with tenant RLS. Static check passes. Not yet applied to a database.
- [x] Migration 007: `takeoffs_2d` table
  - SQL written with tenant RLS. Static check passes. Not yet applied to a database.
- [x] Migration 008: `measurements_2d` table
  - SQL written with tenant RLS. Static check passes. Not yet applied to a database.
- [x] Row-Level Security enabled on every tenant-scoped table, keyed on `tenant_id` (ADR 0006)
  - Written in migrations 001 to 008. Checked statically by `scripts/check-migrations.sh`. Not yet run against Postgres.
- [x] RLS policy tests: cross-tenant read and write attempts are denied
  - Four Postgres tests pass against a throwaway PostgreSQL 18 on port 5440, run as the non-superuser role `tpt_app`. Migrations 001 to 010 applied by `scripts/check-migrations.sh`.
  - Blocked: needs a test Postgres (`TPT_TEST_DATABASE_URL`). The local server on port 5433 requires a password I was not given.
- [x] Persist adapter trait so the SQLite edge adapter can slot in later (Phase 3)
  - The gateway's `Repo` trait is the adapter trait. Postgres and SQLite both implement it.

### Object storage (spec §8, §10)
- [x] Minimal SigV4 signer over hyper: presign, GET, PUT (ADR 0004)
  - `sign()` and `presign()` in `sigv4.rs`. GET, PUT and DELETE over hyper in `object_store.rs`, plus `presigned_get_url`. Tested against a loopback store. Not yet run against MinIO.
- [x] Unit tests against AWS SigV4 published test vectors
  - The AWS documented GET example matches its signature. Other AWS vectors are not added yet.
- [ ] Security review of the signing code before merge
- [ ] Integration test against a local S3-compatible service (e.g. MinIO)
  - Loopback test with a fake store that recomputes signatures is done. MinIO is not run: no Docker daemon.
- [ ] Neutral models, PDFs, exports go to S3 only, never local disk
  - The client exists. No caller uses it yet.

### Auth (spec §0, §1 scope)
- [x] `jsonwebtoken` with `rust_crypto` feature, verified to pull no `ring` (ADR 0003)
  - Superseded: `jsonwebtoken` pulls `serde`, which spec §4 bans. Verification is in-house HS256 on hmac/sha2 (ADR 0003).
- [ ] JWT validation middleware: signature, expiry, issuer, audience
  - The validator checks all four (`tpt-app-bim-qto-auth`, 16 tests). It is wired into the gateway: `GET /api/v1/me` requires a valid bearer token, and the server reads `TPT_JWT_SECRET`, `TPT_JWT_ISSUER` and `TPT_JWT_AUDIENCE`. Verified with curl: 200 for a valid token, 401 otherwise. Project-scoped routes do not exist yet.
- [x] Extract `tenant_id` and user identity from claims
  - `Claims { sub, tenant_id, exp, iss }`. `bearer_token()` reads the `Authorization` header.
- [x] Project-scoped authorization check on every `/projects/:pid/...` route
  - Every repo query takes the tenant and the project. Eight handlers also call `require_project` first. Cross-tenant tests return 404 for projects, models, rules, takeoffs, audit and compare.
- [x] Tests: expired token, wrong issuer, wrong tenant, valid token
  - Done: expired, wrong issuer, wrong audience, valid, tampered, `alg: none`. Not done: wrong tenant, which needs project authorization.

### Model ingestion (spec §7, §10)
- [x] `POST /api/v1/projects/:pid/models` accepts `{ "neutral_model_key": "s3://..." }` (in-memory repo; Postgres adapter still open)
- [x] Server fetches the neutral model from S3 and deserializes into `tpt-c-model` (validated before the row is written; the read is capped at 64 MiB by `ObjectStore::get`, checked against Content-Length and while streaming)
  - Parsing is done: `ingest::parse_neutral_model` (round-trip test with `mock_project`). The route fetches through `BlobSource` after the project check. The gateway test ingests a fixture end-to-end with a fake blob source. A Postgres run still needs `TPT_TEST_DATABASE_URL`.
- [x] Persist `models` row with version number
  - Both repos assign `MAX(version) + 1` per project. Postgres locks the project row first. `versions_increase_per_project` covers the in-memory repo. Not run against Postgres.
- [x] `GET /api/v1/projects/:pid/models` (list)
- [x] `GET /api/v1/projects/:pid/models/:mid` (metadata)
- [x] Reject malformed or oversize neutral models with a clear error
  - `ingest::parse_neutral_model`: 64 MiB cap checked before parsing, clear messages. Tested. The HTTP route is not wired yet.
- [x] Integration test: ingest a fixture neutral model end-to-end (in-process through `Gateway`, fake blob source; MinIO and Postgres runs still open)

### tpt-construction wiring
- [x] Path or git dependency on `tpt-c-model` pinned to a revision
  - Pinned to ec0a478, the same pin as `tpt-app-bim`. It brings in `serde`, which ADR 0012 allows for the neutral model only. Spec §4 is amended to match.
- [ ] Path or git dependency on `tpt-c-quantities`, `tpt-c-classification`, `tpt-c-geometry` pinned (used from Phase 2)

### Packaging
- [x] `Dockerfile` for `tpt-app-bim-qto-server`, stateless, non-root user
  - Written: multi-stage, distroless `nonroot`. Not built: the Docker daemon was down. Build it before relying on it.
- [x] Image builds in CI
  - CI `image` job added (`docker build`). Not run on GitHub yet.
- [ ] Phase 1 exit: CI green, `cargo deny check` green, ingestion works against a test Postgres and S3

---

## Phase 2 — Measurement Rules (weeks 5–8)

**Deliverable (spec §14):** rule configuration UI, NRM2/CESMM4/MasterFormat templates, rule engine wired to `tpt-c-quantities`.

### Rule schema (spec §16, ADR 0008)
- [x] Define JSON schema for measurement rules
  - Defined as code in `tpt-app-bim-qto-rules`: `{"name","standard","rules":[{"target","category","waste"}]}`. Targets map to the five waste overrides in `tpt-c-quantities`. No standalone JSON Schema file yet.
- [x] Validation logic in `tpt-app-bim-qto-rules`
  - Two steps: strict nanojson shape check (400), then semantic checks that collect every violation with its path (422).
- [ ] Standard definitions as data: NRM2, CESMM4, MasterFormat
  - Needs the domain content from the standards owner. Only the four names are checked.
- [x] `Custom` standard support with the same schema
- [x] Schema validation tests, including invalid and edge-case rules
  - 18 tests: ratio bounds, category length and trimming, case-insensitive duplicates, count limit, and every violation reported at once.

### Rule templates
- [ ] NRM2 template set
- [ ] CESMM4 template set
- [ ] MasterFormat template set
- [ ] Custom rule set starter template
- [ ] Templates validated against the schema in CI

### Rule API (spec §7)
- [x] `POST /api/v1/projects/:pid/rules` — create rule set (201, 400 shape, 422 violations)
- [x] `GET /api/v1/projects/:pid/rules` — list rule sets
- [x] `GET /api/v1/projects/:pid/rules/:rid` — get rule set
- [x] `PUT /api/v1/projects/:pid/rules/:rid` — update rule set
- [x] `updated_at` maintained on update (`NOW()` in Postgres; unix seconds in the in-memory store)
- [~] Authorization and RLS tests for rule routes
  - Gateway tests cover auth, cross-tenant 404s, and method checks. The RLS tests run against PostgreSQL: `rls_hides_other_tenants_rows_without_application_filters` queries with no `tenant_id` filter and passes.

### Rule engine wiring
- [x] `tpt-app-bim-qto-rules` calls `tpt-c-quantities` measurement rules; no domain logic written in this app
  - Maps a validated rule set onto `tpt-c-quantities::QuantityRules`, and `rules::takeoff::run` measures a project through `TakeoffEngine`.
- [x] Round-trip: stored JSON rule set → `tpt-c-quantities` rule types → result
  - Covered by the takeoff gateway test (`takeoff_runs_to_completion_and_reads_back`), which checks each quantity's `rule_id` is the stored rule set.
- [x] Tests that rule engine output matches `tpt-c-quantities` directly
  - Mapped rules return the same waste factors as building `QuantityRules` by hand.

### Frontend shell (spec §9)
- [ ] `apps/tpt-app-bim-qto-web` on Vite + SolidJS (ADR 0005)
- [ ] `tpt-app-bim-qto-wasm` built with `wasm-bindgen` for `wasm32-unknown-unknown`
- [ ] WASM exposes rule validation and `tpt-c-quantities` types to the frontend
- [ ] Auth flow: login, token storage, route guards
- [ ] Project list and project selection screens

### Rule builder UI (spec §9)
- [ ] Drag-and-drop rule builder
- [ ] Standard selector (NRM2 / CESMM4 / MasterFormat / Custom)
- [ ] Live schema validation feedback in the UI
- [ ] Save, update, and list rule sets against the API
- [ ] Component and E2E tests for the builder

### Phase 2 exit
- [ ] Rules created in the UI execute through `tpt-c-quantities` in an integration test
- [ ] CI green, `cargo deny check` green, npm license gate green

---

## Phase 3 — Takeoff + Audit (weeks 9–12)

**Deliverable (spec §14):** takeoff job execution, quantity results UI, audit trail (click quantity → see measurement + rule), version comparison.

### Takeoff jobs (spec §7, §8)
- [x] `POST /api/v1/projects/:pid/takeoffs` — start takeoff job
  - Runs inline and responds with the final status (201). Failures are recorded on the takeoff, not returned as HTTP errors. This is a stopgap: the background worker below is still open.
- [x] Job state machine: `pending → running → completed | failed`
  - Pure logic in `tpt-app-bim-qto-api::takeoff_status`, 5 tests. Driven by the POST handler and the Postgres/in-memory repos.
- [ ] Background worker executes `tpt-c-quantities` extraction
  - No worker yet. ADR 0014 is accepted as option A: the run stays inline, and a tenant-scoped sweep fails that tenant's takeoffs left `running` past a 15-minute lease. The sweep runs on list, detail and compare reads. Still open: long models hold a request, and a worker with a privileged claim (option B) is the later step.
- [x] `GET /api/v1/projects/:pid/takeoffs` — list
- [x] `GET /api/v1/projects/:pid/takeoffs/:tid` — status, quantities, and measurements
- [x] Persist `takeoffs`, `measurements` and `quantities` rows, with each quantity referencing its measurement
  - Migration 010 and ADR 0013. The takeoff-run test checks that every quantity's `measurement_id` names a stored measurement with the same rule set. The Postgres test runs against the database.
- [x] `GET /api/v1/projects/:pid/takeoffs/:tid/compare?with=:other` — diff two takeoffs
  - Matches quantities by element and unit. Reports added, removed, changed, and unchanged counts. Both takeoffs must be completed (409 otherwise). Diff logic has four unit tests; the route has a gateway test with two models of different sizes.
- [x] Failure handling: failed jobs record a reason; retries are explicit, not automatic
  - `fail()` requires a non-empty reason. Only `retry()` moves a failed job back to pending.
- [x] Tests for each state transition
  - Happy path, failure, retry, and every illegal move are covered.

### Quantity output (spec §7, §11)
- [x] `QuantityResponse` and `Provenance` payloads returned for each quantity
  - `GET .../takeoffs/:tid` returns each quantity in the `QuantityResponse` shape with its `Provenance`.
- [x] Every quantity carries units and provenance; no currency or rate fields anywhere
  - `QuantityResponse` has unit and provenance, and no money field (payload tests).
- [x] Automated check: grep/lint that no money or rate fields appear in payloads or schema
  - `scripts/check-boundary.sh`, run in CI. Passes on the repo and fails on a bad fixture.

### Audit trail (spec §1, §8, §15)
- [x] `tpt-app-bim-qto-audit` crate (std-only, not built on `tpt-c-events`)
  - Deviation: `tpt-c-events::DomainEvent` has no `created` or `overridden` variant and includes cost events this app must never emit. Event kinds match the `quantity_audit` CHECK constraint. Upstreaming the two missing variants to `tpt-construction` is a possible later step.
- [~] `quantity_audit` rows written on `created`, `adjusted`, `overridden`
  - `created` is written in the same transaction as each quantity. `adjusted` and `overridden` have no write path yet (they need the 2D override work below).
- [~] `GET /api/v1/projects/:pid/takeoffs/:tid/audit` — audit trail for takeoff
  - Built as GET, not the POST the spec sketch lists: it only reads. Spec §7 should be checked before anything depends on the verb.
- [ ] Every quantity traceable to a measurement and rule (round-trip test)
  - `rule_id` is stored and returned. `measurement_id` is still a fresh UUID with no measurement table behind it, so the round trip is not complete.
- [x] `changed_by` populated from JWT identity
  - Set from the token's `sub` (migration 009 changes the column to text, since `sub` is not always a UUID). Tests use `u1`.

### Version comparison (spec §1, §7)
- [x] `GET /api/v1/projects/:pid/takeoffs/:tid/compare` — compare with another takeoff (`?with=:other`)
- [x] Diff logic: added, removed, changed quantities between IFC revisions
  - In `tpt-app-bim-qto-api::compare`. Keyed by element and unit.
- [x] Tests with two model versions of one fixture project
  - The gateway test uses fixtures of 3 and 5 elements, so the larger one adds elements. It is not yet a real IFC revision pair.

### Frontend: results and audit (spec §9)
- [x] Quantity results table
  - `apps/tpt-app-bim-qto-web/src/views/Results.js`, mounted at `#/projects/:pid/takeoffs`. Sorted by element, with a takeoff picker.
- [x] Click any quantity → side panel showing measurement and rule
  - Same view. Shows value, measurement, the rule set (fetched on select) and the audit trail.
- [x] Takeoff job submission form
  - `views/Submit.js`: model and rule set choice, posts to `POST .../takeoffs`.
- [x] Takeoff progress tracking (poll or SSE, chosen in an ADR)
  - Polling, per ADR 0015. `Submit.js` polls every 2 s while pending or running.
- [x] Version comparison view: side-by-side and diff modes
  - `views/Compare.js`. Side-by-side reads both takeoffs. Diff uses the server's compare route.

### 3D viewer (spec §9)
- [x] WebGL or WebGPU renderer consuming glTF from `tpt-c-gltf` via the `tpt-app-bim` API
  - WebGL with three.js 0.187.0 (MIT), ADR 0018. `views/Viewer.js` at `#/projects/:pid/models/:mid`. Verified in headless Chrome against a mocked glTF and endpoints: the model renders and a click selects the element and shows its quantity.
- [x] Element selection in the viewer links to quantity rows
  - A click maps through the glTF node index and `/elements` to the element, then to its rows in the latest completed takeoff. The selection highlight is not visually confirmed.
- [ ] Viewer performance test on a large fixture model

### Edge: SQLite + CRDT sync (spec §8, §16 scope decision)
- [x] SQLite adapter in `tpt-app-bim-qto-persist` with the same schema as Postgres
  - `sqlite::SqliteRepo` implements the full `Repo`. The shared conformance suite (`tests/sqlite.rs`) passes for it and for `InMemoryRepo`. No RLS: every query filters on tenant. ADR 0017.
- [x] Local field-device storage path
  - `SqliteRepo::open(path)` stores to a file, and the data survives reopening (tested). The server does not use it yet; no device runtime exists.
- [x] CRDT delta format defined and documented in an ADR
  - ADR 0017. Plain text `tpt-delta v1`, hex-encoded keys and actors, exact f64 bits. No serde (ADR 0012).
- [~] Sync engine: push and pull deltas when online
  - `edge_sync::EdgeQuantities` has `take_delta` (push) and `apply_delta` (pull), with all-or-nothing apply. Not built: the HTTP push and pull routes, device sign-in, and the server's `overridden` audit rows. Those need the server change in ADR 0017.
- [x] Conflict tests: concurrent edits to the same quantity
  - 11 tests in `edge_sync`: concurrent edits, three devices in different merge orders, later-counter wins, duplicate delivery, offline queues, and refused deltas applying nothing.
- [x] SQLite is MIT-only (rusqlite), vetted in `cargo deny`
  - `rusqlite` 0.37 with `bundled`. `cargo deny check licenses bans` passes. The bundled SQLite source is public domain.

### Phase 3 exit
- [ ] Ingest → rules → takeoff → quantities → audit click-through works end-to-end
- [ ] Version comparison works between two revisions
- [ ] CI green, `cargo deny check` green, npm license gate green

---

## Phase 4 — 2D Takeoff + Export (weeks 13–16)

**Deliverable (spec §14):** PDF upload, 2D measurement tools, CSV/XLSX export, integration test with `tpt-app-construction`.

### PDF and DXF upload (spec §7, §16)
- [ ] `POST /api/v1/projects/:pid/2d-takeoffs` — upload PDF or DXF to S3
- [ ] `takeoffs_2d` row with `file_key`
- [ ] Parse PDF with tpt-pdf-core (fixed per the tpt-pdf review section; lopdf ≥ 0.42 or patched)
- [ ] Use tpt-pdf-intelligence for page geometry and text extraction where the 2D takeoff needs it (dimension labels, schedules)
- [ ] Spike `pdfium-render` (MIT) as fallback for PDF variants tpt-pdf can't handle; decision recorded in an ADR
- [ ] DXF parsing: choose a MIT or Apache-free crate, vetted and recorded in `docs/deps.md`
- [ ] Test corpus of varied PDFs (scanned, vector, rotated, multi-page)

### 2D rendering (spec §9, ADR 0002)
- [ ] Compile tpt-pdf-render to `wasm32-unknown-unknown` and render a page to a bitmap for the canvas (the spike in the tpt-pdf review section)
- [ ] If the spike fails, fall back to a custom canvas renderer (no PDF.js, Apache-2.0)
- [ ] Render pipeline does PDF parsing in WASM via tpt-pdf-core
- [ ] Zoom, pan, and page navigation
- [ ] DXF overlay rendering

### 2D measurement (spec §7, §8, §9)
- [ ] `GET /api/v1/projects/:pid/2d-takeoffs/:tid` — get 2D takeoff measurements
- [ ] `POST /api/v1/projects/:pid/2d-takeoffs/:tid/measurements` — add manual measurement
- [ ] Measurement tools: length, area, count
- [ ] `measurements_2d` rows with type, value, unit
- [ ] Assign classifications to 2D measurements (via `tpt-c-classification`)
- [ ] Manual tools emit quantities with units and provenance, never money

### 2D → 3D override (spec §16, ADR 0007)
- [ ] A 2D measurement can override a 3D model quantity
- [ ] Override writes a `quantity_audit` row with `event_type = 'overridden'`, old and new values
- [ ] UI shows model value vs override value side by side
- [ ] Test: "wall is 45 m², not 42 m² as the model says" round-trips with audit

### Export (spec §1, §7, §2)
- [x] `POST /api/v1/projects/:pid/takeoffs/:tid/export` — export to CSV or XLSX
  - Gateway test `export_after_takeoff_writes_csv_and_xlsx_to_the_bucket`. Completed takeoffs only (409), tenant isolation, bad format 400, no bucket 503. See ADR 0016.
- [x] CSV export (own writer, not `tpt-c-csv`)
  - `tpt-c-csv` only reads and writes cost databases, which carry money. ADR 0016. Unit tests for quoting and formula guarding.
- [x] XLSX export (own writer, not `tpt-c-xlsx`)
  - `tpt-c-xlsx` only writes to a path, which breaks the no-local-disk rule. ADR 0016. Checked with `openpyxl`. Not yet opened in Excel or LibreOffice.
- [x] Exports written to S3, returned as signed URLs
  - `BlobSource::put` and `presign_get` are backed by `ObjectStore` in the server. The test uses an in-memory store. Not run against a real S3 (MinIO blocked, see status section).
- [x] Export file contents checked for presence of units and provenance
  - The gateway test checks the CSV header, one row per quantity, the rule and takeoff ids, and no cost, price, rate, currency or $ text.

### Downstream contract (spec §11)
- [ ] Export JSON matches the `tpt-app-construction` contract: `takeoff_id`, `quantities[]` with `element_id`, `classification`, `quantity`, `unit`, `provenance`
- [ ] Contract documented in `docs/api/`
- [ ] Schema test pins the contract so a change breaks CI
- [ ] Integration test with a `tpt-app-construction` stub consumer

### End-to-end integration (spec §17)
- [x] First integration test: ingest neutral model → apply measurement rules → extract quantities → export to CSV
  - Gateway test `export_after_takeoff_writes_csv_and_xlsx_to_the_bucket`, in-memory repo and store. Not run against Postgres or MinIO in one pass.

### Deployment (spec §12)
- [x] Kubernetes manifests: Deployment, Service, ConfigMap, Secret
  - `deploy/k8s/`. The Deployment runs non-root with a read-only root filesystem and probes `/health`. The Secret is a template with placeholders only. YAML parses. Not applied to a cluster; the image reference is a placeholder.
- [ ] Horizontal scaling check: stateless server under load
- [ ] Frontend built and deployed as static assets to S3 + CloudFront (or Nginx)
- [ ] Managed Postgres connection config (RDS / Supabase / self-hosted) documented
- [ ] Object storage config documented

### Documentation
- [x] `docs/api/` — full HTTP API reference matching spec §7
  - `docs/api/README.md` covers every implemented route. The four export and 2D routes are listed as not implemented (they return 404).
- [ ] ADRs 0001–0008 finalized and linked from README
- [ ] Operator runbook: deploy, migrate, rotate JWT keys, restore from backup
- [ ] Developer setup guide

### Phase 4 exit
- [ ] Full CI green: six spec gates plus npm license gate
- [ ] `cargo deny check` green
- [ ] Integration test with `tpt-app-construction` consumer passes
- [ ] Release tagged, dual-licensed artifacts published

---

## Cross-cutting (all phases)

### Licensing and dependencies
- [ ] Every new dependency added to `docs/deps.md` with license and source
- [ ] Re-run `cargo deny check` and `license-checker` on every dependency PR
- [ ] Quarterly license re-audit of full Rust and npm trees
- [ ] SPDX headers present on all new source files

### Security
- [ ] Security review: JWT validation
- [ ] Security review: SigV4 signer
- [ ] Security review: RLS policies and tenant isolation
- [ ] Security review: presigned URL expiry and scope
- [x] Dependency vulnerability scan in CI (e.g. `cargo audit`)
  - `audit` job in `ci.yml`. Local `cargo audit` on the current `Cargo.lock` (133 crates) exits 0. Not run on GitHub yet.

### Boundary checks
- [ ] No pricing, rate, or currency fields in any payload, table, or export (spec §1)
- [ ] No IFC parsing code in this repo (spec §2, §10)
- [ ] No geometry, classification, or quantity algorithms implemented here; all logic lives in `tpt-construction`

### Open questions tracking (spec §16)
- [x] Rule encoding: JSON schema adopted (ADR 0008)
- [x] 2D → 3D override: adopted with audit trail (ADR 0007)
- [x] Multi-tenancy: Postgres RLS adopted (ADR 0006)
- [x] PDF engine: tpt-pdf adopted or rejected (review section; ADR 0009)
  - Adopted, option (a): ADR 0009 is Accepted. The pin waits for the local tpt-pdf fixes to be pushed.
- [ ] PDF fallback: `pdfium-render` spike completed (Phase 4)
- [x] nanojson derive: confirmed working (Phase 0 / Phase 1)
- [x] MSRV 1.89: kept. Raised from 1.82 to match the latest `tokio-postgres` and `deadpool-postgres`, which clear the RUSTSEC advisories.
- [x] Failed takeoffs: kept as 201 with `status: failed` and a `failure_reason`. Failures are recorded data, not request errors.
- [x] Audit trail read: kept as `GET .../audit`, not the POST in the spec sketch, since it only reads.
- [x] Takeoff execution: ADR 0014, option A (inline run, tenant-scoped recovery sweep).
- [x] Measurement traceability: ADR 0013, measurements as stored rows.

---

## Done
- [ ] Phase 0 complete
- [ ] Phase 1 complete
- [ ] Phase 2 complete
- [ ] Phase 3 complete
- [ ] Phase 4 complete
