# tpt-app-bim-qto-persist

Persistence adapters for tpt-app-bim-qto. The crate has three parts:

- **Postgres** (`postgres`): a pooled implementation of the gateway's `Repo`, with row-level security (ADR 0006).
- **SQLite** (`sqlite`): the same `Repo` for the edge store on field devices (ADR 0017).
- **S3-compatible object storage** (`object_store`, `sigv4`): a minimal client for MinIO and AWS S3, with request signing written by hand (ADR 0004).

It also holds the edge quantity-override store and its delta format (`edge_sync`, ADR 0017).

## Status

Work in progress. The Postgres and SQLite adapters use the same tables, defined by the migrations in `migrations/` (`001` to `010`). Integration tests are in `tests/`. The remaining work is tracked in [todo.md](../../todo.md).

## What it contains

| Module | Purpose |
|---|---|
| `postgres` | `PgRepo`: pooled Postgres (`deadpool-postgres`, plain TCP). Every query runs in a transaction that sets `app.tenant_id` for RLS. |
| `sqlite` | `SqliteRepo`: SQLite (`rusqlite`, bundled), with `open` and `open_in_memory`. |
| `object_store` | `ObjectStore`: path-style `put`, `get`, `delete` and `presigned_get_url`. Plain `http://` only. |
| `sigv4` | AWS Signature Version 4: `sign`, `presign`, and the helpers they use. Pure functions, with no clock. |
| `edge_sync` | `EdgeQuantities`: quantity overrides held as last-writer-wins registers, with a text delta format. |
| `migrations/` | SQL files `001_projects.sql` to `010_measurements.sql`, checked by `scripts/check-migrations.sh`. |

## Usage

Postgres, behind the gateway:

```rust
use tpt_app_bim_qto_persist::postgres::PgRepo;

// Connect as a role that does NOT own the tables and is NOT a superuser.
// Owners and superusers bypass RLS, so the policies would not apply.
let repo = PgRepo::connect("postgres://app_user:secret@db:5432/tpt", 16)?;
```

SQLite on a field device:

```rust
use tpt_app_bim_qto_persist::sqlite::SqliteRepo;

let repo = SqliteRepo::open("/var/lib/tpt/site.db")?;
```

Edge quantity overrides, synced as text deltas:

```rust
use tpt_app_bim_qto_persist::edge_sync::EdgeQuantities;

let mut device = EdgeQuantities::new("device-7");
device.set("q-1", 13.0)?;           // queued as a local op
let delta = device.take_delta();    // text, starts with "tpt-delta v1"

let mut server = EdgeQuantities::new("server");
server.apply_delta(&delta)?;        // parses the whole delta before merging
```

Object storage: build an `ObjectStoreConfig` with an `endpoint` (plain `http://`), a `region` and `Credentials`, then pass it to `ObjectStore::new`. The server reads the endpoint and keys from the `TPT_S3_*` environment variables.

## Design notes

- **Tenant isolation, two layers.** Postgres RLS keys on `app.tenant_id`, and the SQL also filters on `tenant_id`. SQLite has no RLS, so every statement filters on `tenant_id` and that filter is the only guard (ADR 0017).
- **Same schema.** The SQLite tables mirror the Postgres migrations. Timestamps are Unix seconds, and ids are random 128-bit hex in UUID layout.
- **Plain TCP and plain HTTP.** The database (`NoTls`) and the object store are reached on a private network. TLS terminates at the ingress, so no TLS stack is compiled in.
- **Edge deltas.** `apply_delta` parses the whole delta before it merges anything, so a malformed delta changes nothing. The format is plain text, with no serde (ADR 0012).
- **Synchronous SQLite.** Each call holds a mutex for one short transaction and never awaits while holding it.

## Licence and dependencies

Dual-licensed under MIT OR Apache-2.0. Dependencies are MIT or Apache-2.0 or both, and `rusqlite` is MIT with bundled SQLite, which is public domain (see [docs/deps.md](../../docs/deps.md) and `deny.toml`).

## Testing

```sh
cargo test -p tpt-app-bim-qto-persist
```

The Postgres tests run only when `TPT_TEST_DATABASE_URL` is set. Without it they are skipped. The SQLite and `edge_sync` tests do not need a server.

## Related decisions

- [ADR 0004](../../docs/adr/0004-s3-client-sigv4.md): S3 client and SigV4.
- [ADR 0006](../../docs/adr/0006-multi-tenancy-postgres-rls.md): Postgres RLS.
- [ADR 0013](../../docs/adr/0013-measurements-as-stored-rows.md): measurements as stored rows.
- [ADR 0017](../../docs/adr/0017-edge-sqlite-and-crdt-sync.md): edge SQLite and CRDT sync.

See [CHANGELOG.md](CHANGELOG.md) for release history.
