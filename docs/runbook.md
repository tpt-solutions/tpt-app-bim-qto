# Operator runbook

This runbook covers the **multi-user** deployment: Postgres with row-level security, S3, and Kubernetes. The default local single-user mode (ADR 0019) needs none of this. It stores data in SQLite under `TPT_DATA_DIR` and files on local disk. Back it up by copying that directory while the server is stopped.

Audience: the person who deploys, migrates and supports the server. Covers deploy, migrate, JWT secret rotation, and restore from backup. Each section says what the software does today and what it does not do yet.

## What runs where

| Component | Holds state? | Notes |
|---|---|---|
| `tpt-app-bim-qto-server` | No | Stateless. Scale horizontally (`deploy/k8s/deployment.yaml`, 2 replicas). |
| PostgreSQL | Yes | Projects, models, rule sets, takeoffs, quantities, audit. Row-Level Security by `tenant_id` (ADR 0006). |
| S3-compatible object store | Yes | Neutral models (input) and CSV/XLSX exports (output). Never local disk. |
| `tpt-app-bim` | External | Produces the neutral model in S3. Its key convention is not yet confirmed (todo.md). |

## Deploy

1. Build and push the image. The Dockerfile is multi-stage, distroless `nonroot`. CI builds the image (`image` job) but does not push it yet, so the push is manual.
2. Copy `deploy/k8s/secret.example.yaml` to a real Secret, fill in the values, and apply it through your secret manager. Do not commit the filled file.
3. Set the image reference in `deploy/k8s/deployment.yaml`. It still reads `REPLACE_WITH_REGISTRY/...` in the repo.
4. Apply the ConfigMap, Secret, Deployment and Service.
5. Check `GET /health` returns `{"status":"ok"}` on each pod.

Not verified: the manifests have not been applied to a cluster, and the image has not been built on a machine with Docker.

### Shutdown

On SIGTERM the server stops accepting connections and drains for `TPT_SHUTDOWN_GRACE_SECS` (default 25). The pod's `terminationGracePeriodSeconds` is 30, so the drain finishes before SIGKILL. Keep the grace period above the drain window if you change either value.

Not verified: a SIGTERM test. It cannot run on Windows.

## Migrate

Migrations are plain SQL in `crates/tpt-app-bim-qto-persist/migrations/`, numbered 001 to 010. There is no migration runner yet: apply them in order with `psql`, and stop on the first error.

```sh
for f in crates/tpt-app-bim-qto-persist/migrations/*.sql; do
  psql "$DATABASE_URL" -v ON_ERROR_STOP=1 -f "$f" || break
done
```

Run migrations as the owner role. The application connects as a role that does **not** own the tables and is not a superuser, so RLS applies to it (ADR 0006). Grant that role `SELECT, INSERT, UPDATE, DELETE` on the tables and `USAGE` on the sequences it needs.

Before a production migration, run `./scripts/check-migrations.sh` against a copy of the schema. It checks that every tenant table enables and forces RLS and has a `tenant_isolation` policy.

There is no down migration. Roll back by restoring the backup taken before the migration (see Restore).

## Rotate the JWT secret

Authentication uses one HS256 secret, `TPT_JWT_SECRET`, held in the Secret. The server reads it at start-up.

1. Generate a new secret of at least 32 bytes.
2. Update the Secret and restart the pods (`kubectl rollout restart`).
3. Every token signed with the old secret is rejected from the moment the new pods start. Users must sign in again. Plan the rotation for a quiet period.

Not supported yet: running two secrets side by side, so old tokens keep working during a handover. If you need zero-downtime rotation, that needs a code change and a new decision (ADR 0003 is still open on the issuer).

## Restore from backup

There are two stores. Restore both to the same point in time, or the state will not match.

**PostgreSQL.** Use the managed service's point-in-time restore (RDS, Supabase) or `pg_dump` and `pg_restore` for self-hosted. After a restore, run `./scripts/check-migrations.sh` and the database tests against the restored copy before you switch traffic.

**Object store.** Enable object versioning on the bucket. Neutral models and exports are referenced by key from Postgres, so a restored database with missing objects shows errors on those models and exports. Export links are presigned and expire, so a restored export link is not usable after expiry; re-run the export.

A restore has not been rehearsed. Do one on a staging copy before you rely on it.

## Managed Postgres and TLS

**Current limit:** the Postgres adapter is built without TLS (`tokio-postgres` with no TLS feature). A managed database that requires TLS, such as RDS or Supabase with `sslmode=require`, cannot be reached directly from the server. Until this is decided (todo.md, Phase 1 persistence):

- Keep the database on a private network that only the server can reach, with TLS not needed.
- Or run a TLS-terminating proxy beside the server. The server then connects in plain text to the proxy on localhost, so the proxy must share the pod and nothing else may reach it.

Either way, the connection string role must not own the tables (see Migrate).

## Object storage

Set `TPT_S3_ENDPOINT` (plain `http://host[:port]` only), `TPT_S3_REGION`, `TPT_S3_ACCESS_KEY`, `TPT_S3_SECRET_KEY` and `TPT_S3_EXPORT_BUCKET`. Unset `TPT_S3_ENDPOINT` means local disk under `TPT_DATA_DIR/objects`. The S3 path is not yet run against a real S3 (todo.md).

## Health and logs

- `GET /health` returns 200 when the process is up. It does not check Postgres or S3.
- Logs are structured. A route that needs a database without `TPT_DATABASE_URL` returns 503, and the server logs a warning at start-up.
- `TPT_STORE=memory` is for development only. It loses data on restart and must not run in production.

## Open items

These are tracked in [todo.md](../todo.md) and are not yet done:

- The JWT issuer and audience values are not fixed (ADR 0003).
- The neutral-model S3 key convention is not confirmed with the `tpt-app-bim` author.
- The image is not pushed by CI.
- The server does not run a migration runner.
