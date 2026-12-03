# tpt-app-bim-qto-server

The unified backend binary for tpt-app-bim-qto. It wires the HTTP gateway (`tpt-app-bim-qto-api`) to the JWT validator (`tpt-app-bim-qto-auth`) and the storage adapters (`tpt-app-bim-qto-persist`), then serves them.

The process is stateless. All data lives in Postgres and object storage. The one exception is the development store (`TPT_STORE=memory`), which is held in process memory and lost on restart.

## Status

Work in progress. `/health`, `/api/v1/me`, and the project, model, rule-set and takeoff routes are wired. The routes are listed in the [API crate README](../../crates/tpt-app-bim-qto-api/README.md).

## Running

```sh
TPT_BIND_ADDR=127.0.0.1:8080 cargo run -p tpt-app-bim-qto-server
curl http://127.0.0.1:8080/health   # {"status":"ok"}
```

For local development without a database:

```sh
TPT_STORE=memory TPT_BIND_ADDR=127.0.0.1:8080 cargo run -p tpt-app-bim-qto-server
```

## Configuration

All configuration comes from the environment. In Kubernetes these come from a ConfigMap and Secret.

| Variable | Default | Meaning |
|---|---|---|
| `TPT_BIND_ADDR` | `127.0.0.1:8080` | Listen address. |
| `TPT_SHUTDOWN_GRACE_SECS` | `25` | Drain window after SIGTERM or Ctrl-C. |
| `TPT_JWT_SECRET` | unset | HS256 shared secret, at least 32 bytes. Unset means protected routes return 401. |
| `TPT_JWT_ISSUER` | unset | If set, tokens must carry this `iss`. |
| `TPT_JWT_AUDIENCE` | unset | If set, tokens must carry this `aud`. |
| `TPT_DATABASE_URL` | unset | `postgres://user:pass@host:port/db`. Unset means data routes return 503. |
| `TPT_STORE` | unset | `memory` for an in-process development store. Takes precedence over `TPT_DATABASE_URL`. |
| `TPT_S3_ENDPOINT` | unset | Plain `http://host[:port]` for the object store that holds neutral models. Unset means model ingestion returns 503. |
| `TPT_S3_REGION` | default in code | Region used for SigV4 signing. |
| `TPT_S3_ACCESS_KEY`, `TPT_S3_SECRET_KEY` | unset | Credentials for the object store. |
| `TPT_S3_EXPORT_BUCKET` | unset | Bucket that CSV and XLSX takeoff exports are written to. Unset means exports return 503. |

Set `TPT_DATABASE_URL` to a role that does not own the tables and is not a superuser. Owners and superusers bypass row-level security, so tenant isolation would not hold (ADR 0006).

## Behaviour

- **Logs.** One JSON object per line on stdout.
- **Shutdown.** The server stops accepting connections on Ctrl-C, and on SIGTERM on Unix (Kubernetes sends SIGTERM). In-flight requests have `TPT_SHUTDOWN_GRACE_SECS` to finish.
- **Degraded mode.** Missing optional configuration does not stop the server. Each route that needs the missing piece returns 401 or 503. `/health` always returns 200.

## Building

```sh
cargo build -p tpt-app-bim-qto-server --release
```

The root [Dockerfile](../../Dockerfile) builds the same binary for the container image.

## Testing

```sh
cargo test -p tpt-app-bim-qto-server
```

The binary has no tests of its own yet. The gateway's behaviour is tested in `tpt-app-bim-qto-api`. Configuration parsing and startup wiring in `main.rs` are not covered.

## Licence

Dual-licensed under MIT OR Apache-2.0. See [LICENSE-MIT](../../LICENSE-MIT) and [LICENSE-APACHE](../../LICENSE-APACHE).

See [CHANGELOG.md](CHANGELOG.md) for release history.
