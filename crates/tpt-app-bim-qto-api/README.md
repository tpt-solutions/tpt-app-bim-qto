# tpt-app-bim-qto-api

HTTP gateway for tpt-app-bim-qto. It validates bearer tokens, routes requests to the storage and export code, and returns JSON. It is built on hyper directly, with routing written by hand (see [ADR 0010](../../docs/adr/0010-http-stack-hyper-not-axum.md)).

This crate holds no measurement or quantity logic. Those live in `tpt-construction`, reached through `tpt-app-bim-qto-rules`. The gateway passes quantities through with their unit and provenance. It never emits money, rates or currency (spec §1).

## Status

Work in progress. Projects, models, rule sets, takeoff jobs, takeoff audit and comparison, and export are implemented in the gateway and covered by unit tests against the in-memory repo. The Postgres and S3 adapters live in [`tpt-app-bim-qto-persist`](../tpt-app-bim-qto-persist/). The remaining work is tracked in [todo.md](../../todo.md).

## What it contains

| Module | Purpose |
|---|---|
| `lib` | `Gateway` and `handle`: the request router, the auth check and the error bodies. |
| `repo` | The `Repo` trait, the storage interface. `InMemoryRepo` for tests and `TPT_STORE=memory`, `UnavailableRepo` for "no database configured". |
| `blobs` | The `BlobSource` trait for reading neutral-model bytes. `NoBlobs` is the default. |
| `ingest` | Neutral-model parsing into `tpt-c-model::Project`. This is the only module that uses serde (ADR 0012). Input is capped at 64 MiB. |
| `takeoff_status` | Takeoff job lifecycle: `pending -> running -> completed | failed`, with `retry()` only on an explicit call. |
| `compare` | Diff of two takeoffs' quantities, matched by `(element_id, unit)`. |
| `export` | CSV writer for quantities. |
| `xlsx` | Minimal `.xlsx` writer with an uncompressed ZIP container (ADR 0016). |
| `payload` | Quantity response bodies with provenance. |
| `resources` | Request and response bodies for projects, models, rule sets and takeoffs. |

JSON is written and parsed by hand with `nanojson` (ADR 0011). Parsing is strict: unknown fields are rejected.

## Routes

All routes except `/health` need `Authorization: Bearer <JWT>`. Tokens are checked first. A project that belongs to another tenant returns the same 404 as one that does not exist.

| Method | Path | Notes |
|---|---|---|
| GET | `/health` | Returns `{"status":"ok"}`. No auth. |
| GET | `/api/v1/me` | Returns `{"sub","tenant_id"}` for the token. |
| GET, POST | `/api/v1/projects` | List or create projects. |
| GET, POST | `/api/v1/projects/{project}/models` | List or register neutral models. |
| GET | `/api/v1/projects/{project}/models/{model}` | One model. |
| GET, POST | `/api/v1/projects/{project}/rules` | List or create measurement rule sets. |
| GET, PUT | `/api/v1/projects/{project}/rules/{rule}` | Read or replace a rule set. |
| GET, POST | `/api/v1/projects/{project}/takeoffs` | List or submit takeoff jobs. |
| GET | `/api/v1/projects/{project}/takeoffs/{takeoff}` | Job status and results. |
| GET | `/api/v1/projects/{project}/takeoffs/{takeoff}/audit` | Audit events for the takeoff's quantities. |
| GET | `/api/v1/projects/{project}/takeoffs/{takeoff}/compare` | Diff against another takeoff. |
| POST | `/api/v1/projects/{project}/takeoffs/{takeoff}/export` | Writes CSV or XLSX to object storage and returns a presigned URL (valid 15 minutes). |

Errors use one JSON shape, built by `error_body(code, message)`. A method the route does not allow returns 405 with a `method_not_allowed` error that names the permitted method.

Request bodies are capped at 64 KiB (`MAX_JSON_BODY_BYTES`). A takeoff that stays `running` for longer than 15 minutes (`TAKEOFF_LEASE_SECS`) is treated as interrupted and can be retried (ADR 0014).

## Usage

The server binary wires the gateway up. To use it in a test or another host:

```rust
use tpt_app_bim_qto_api::{blobs::NoBlobs, repo::InMemoryRepo, Gateway};
use tpt_app_bim_qto_auth::Validator;

let validator = Validator::new(b"a-secret-of-at-least-32-bytes-long!!")
    .with_issuer("https://issuer.example")
    .with_audience("tpt-app-bim-qto");
let gateway = Gateway::new(Some(validator), InMemoryRepo::default(), NoBlobs);

// Inside an async fn, with a hyper request and the current Unix time:
// let response = gateway.handle(request, now_unix_secs).await;
```

`Gateway::new` takes `None` for the validator when no secret is configured. In that case protected routes return 401.

## Design notes

- **Tenant isolation.** Every `Repo` method takes the caller's tenant and returns only that tenant's rows. This mirrors the Postgres row-level security policy (ADR 0006).
- **Boundary.** Quantities leave the gateway with a unit and provenance. No money, rate or currency field exists in any payload, table or export (spec §1).
- **Dependencies.** The crate depends on `tpt-app-bim-qto-auth`, `-audit` and `-rules`, plus `tpt-c-model`. It does not depend on `tpt-app-bim-qto-persist`, so it stays free of the S3 client. The server supplies the S3-backed `BlobSource`.

## Related decisions

- [ADR 0004](../../docs/adr/0004-s3-client-sigv4.md): S3 client and SigV4.
- [ADR 0006](../../docs/adr/0006-multi-tenancy-postgres-rls.md): Tenancy through Postgres RLS.
- [ADR 0010](../../docs/adr/0010-http-stack-hyper-not-axum.md): hyper, not axum.
- [ADR 0011](../../docs/adr/0011-nanojson-without-derive.md): nanojson without derive macros.
- [ADR 0012](../../docs/adr/0012-serde-for-neutral-model-only.md): serde only at the neutral-model boundary.
- [ADR 0014](../../docs/adr/0014-takeoff-execution.md): takeoff execution.
- [ADR 0016](../../docs/adr/0016-export-writers.md): export writers.

## Testing

```sh
cargo test -p tpt-app-bim-qto-api
```

Most tests run the gateway against `InMemoryRepo`. Postgres behaviour is tested in `tpt-app-bim-qto-persist`.

## Licence

Dual-licensed under MIT OR Apache-2.0. See [LICENSE-MIT](../../LICENSE-MIT) and [LICENSE-APACHE](../../LICENSE-APACHE).

See [CHANGELOG.md](CHANGELOG.md) for release history.
