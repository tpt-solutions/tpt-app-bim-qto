# Dependency register

Every dependency is recorded here with its licence and source (todo.md, cross-cutting). The licence comes from `cargo metadata` and was checked against the crates.io entry.

Rust direct dependencies (workspace, as of 2026-12-03):

| Crate | Version | Licence | Used by | Source | Notes |
|---|---|---|---|---|---|
| `hyper` | 1.13.0 | MIT | api, server, persist | crates.io | Features: `http1`, `client`, `server`. No default features. |
| `hyper-util` | 0.1.21 | MIT | server | crates.io | Features: `tokio`, `http1`, `server-graceful`. |
| `http` | 1.6.0 | MIT OR Apache-2.0 | api, server | crates.io | Dual licence; MIT option used. |
| `http-body-util` | 0.1.5 | MIT | api, server | crates.io | |
| `bytes` | 1.12.2 | MIT | api, server | crates.io | |
| `tokio` | 1.54.1 | MIT | server | crates.io | Features: `rt-multi-thread`, `net`, `macros`, `signal`, `time`, `sync`. |
| `nanojson` | 0.6.0 | MIT | api, server | crates.io | Features: `std` only. `derive` is off (no proc-macros, spec §4). |
| `tokio-postgres` | 0.7.19 | MIT OR Apache-2.0 | persist | crates.io | `default-features = false`, no TLS (private network, as for S3). Pinned latest for the RUSTSEC-2026-0178 fix. |
| `deadpool-postgres` | 0.14.2 | MIT OR Apache-2.0 | persist | crates.io | Feature: `rt_tokio_1` only. Pool for `PgRepo`. |
| `tpt-c-quantities` | 0.1.0 | MIT OR Apache-2.0 | rules | git (tpt-construction @ `ec0a478`) | Waste-factor overrides the rule sets map onto. Same pin as `tpt-c-model`. |
| `hmac` | 0.12.1 | MIT OR Apache-2.0 | auth, persist | crates.io | HMAC-SHA256 for HS256 (ADR 0003) and SigV4 (ADR 0004). MIT option used. |
| `sha2` | 0.10.9 | MIT OR Apache-2.0 | auth, persist | crates.io | SHA-256. MIT option used. |

Engine dependency, pinned (ADR 0007 in tpt-app-bim, ADR 0012 here):

| Crate | Pin | Licence | Notes |
|---|---|---|---|
| `tpt-c-model` | git `tpt-solutions/tpt-construction` rev `ec0a478c507fcd9002b46784048402a2bad2ea7b` | per upstream | The same pin as `tpt-app-bim`. Used by `tpt-app-bim-qto-api::ingest`. Brings in `serde` and `serde_derive`, allowed by ADR 0012. |
| `serde_json` | 1.x | MIT OR Apache-2.0 | `tpt-app-bim-qto-api` only, in `ingest`. Allowed by ADR 0012 for neutral-model parsing. |
| `serde` | 1.x (transitive) | MIT OR Apache-2.0 | Only under `tpt-c-model` and the api crate. See ADR 0012. |

Pending git dependency (not yet in `Cargo.toml`; needs its pinned commit first):

| Crate | Source | Licence | Notes |
|---|---|---|---|
| `tpt-pdf-core` (and the other `tpt-pdf-*` crates Phase 4 needs) | git `tpt-solutions/tpt-pdf`, branch `master`, pin TBD | MIT OR Apache-2.0 | Our fork with the licence fixes in ADR 0009. `lopdf` 0.33 advisory RUSTSEC-2026-0187 is still open. |

Crates ruled out and why:

| Crate | Reason |
|---|---|
| `axum` | `sync_wrapper` is Apache-2.0 only. See [ADR 0010](adr/0010-http-stack-hyper-not-axum.md). |
| `serde`, `serde_json` | Spec §4 bans them. Exception in ADR 0012 for the neutral model only. `jsonwebtoken` pulls them in, so it is not used (ADR 0003). |
| `jsonwebtoken` | Depends on `serde` and `serde_json`. See ADR 0003. |
| `ring` | Apache-2.0 only in the tree. Banned in `deny.toml`. |
| `openssl`, `openssl-sys` | Apache-2.0 only. Banned. |
| `webpki-roots` | MPL-2.0. Banned. |
| `sqlx` | Pulls `webpki-roots` or `openssl`. Banned. |
| `pdf` | Apache-2.0 only. Use `lopdf` (MIT). |

Verified on 2026-12-03: `cargo deny check` passes with the current tree, and `openssl`, `ring`, `webpki-roots` and `sync_wrapper` are absent from it.
