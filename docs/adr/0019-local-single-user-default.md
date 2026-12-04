# ADR 0019: Local single-user mode is the default; S3 and Postgres are optional

Status: Accepted (2026-12-04). Amends spec §8 ("Never local disk"), spec §12 (deployment), and spec §1 multi-tenancy (scope). Narrows ADR 0006 and ADR 0004.

## Context

The spec assumes a multi-user server: Postgres with row-level security per tenant, JWT login, S3 for every file, and Kubernetes. That makes the app hard to run for one person on a laptop. The product owner has confirmed the app was never meant to be multi-user, and that more people should be able to run it.

## Decision

1. **Local mode is the default.** With no `TPT_DATABASE_URL` set, the server stores data in SQLite under `TPT_DATA_DIR` (default `./data`). It needs no Postgres, no Docker and no network service.
2. **Files go to local disk by default.** Neutral models, exports, and any future PDFs or DXFs are stored under `TPT_DATA_DIR/objects/<bucket>/<key>`. S3 is used only when `TPT_S3_ENDPOINT` is set, behind the same `BlobSource` trait.
3. **Local mode is single-user.** It runs as one fixed identity (`sub = "local"`, `tenant_id = "local"`) and needs no bearer token. To keep that safe, the server refuses to start in local mode on a non-loopback address. Binding a non-loopback address requires `TPT_JWT_SECRET`, which turns on normal authentication.
4. **Postgres, RLS, JWT and Kubernetes stay, as the multi-user deployment path.** Nothing is removed. Row-level security (ADR 0006) applies when `TPT_DATABASE_URL` is set. SQLite has no RLS, and every query filters on the tenant (ADR 0017), which is enough for one tenant.
5. **Local export links are not time-limited.** A presigned S3 URL expires after 15 minutes. A local file link is served only to the local identity, on the loopback address, so it has no expiry. This is a known gap for local mode and should be read as such.

## Consequences

- The default run is `cargo run -p tpt-app-bim-qto-server`, with no environment variables and no database.
- `TPT_STORE=memory` remains for tests and throwaway runs.
- The SQLite and local file paths get tests of their own. The Postgres and S3 paths are unchanged.
- Sync between devices (ADR 0017) is still a later step. Local mode does not change it.
- Anyone who needs several users or a shared server uses the Postgres and S3 configuration from `docs/runbook.md`.

## Alternatives considered

- **Keep Postgres as the only store, with a local Postgres for development.** Rejected: it still needs a service to install and run, and it does not solve the single-user case.
- **Local disk for all deployments, including multi-user.** Rejected: multi-user needs shared storage, which local disk cannot give across replicas.
- **Keep the S3 requirement and add a MinIO container.** Rejected for the default path: MinIO's binaries are no longer published (todo.md), and it still needs Docker.

## Not decided

- Whether local mode gets a file-based backup command.
- Whether the local export link should carry an expiry anyway, using a signed token.
