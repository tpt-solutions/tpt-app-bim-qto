# Changelog

All notable changes to `tpt-app-bim-qto-persist` are recorded here.

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the crate uses [Semantic Versioning](https://semver.org/spec/v2.0.0.html). The crate is not published (`publish = false`), so no version has been released yet.

## [Unreleased]

### Added

- `PgRepo`: pooled Postgres implementation of the gateway's `Repo`, with `app.tenant_id` set per transaction for row-level security (ADR 0006).
- Migrations `001_projects.sql` to `010_measurements.sql`: projects, models, rule sets, takeoffs, quantities, quantity audit (with actor), 2D takeoffs and measurements.
- `SqliteRepo`: SQLite implementation of `Repo` for the edge store, with the same tables as Postgres (ADR 0017).
- `EdgeQuantities`: quantity overrides held as `tpt-c-sync` last-writer-wins registers, with `take_delta` and `apply_delta` for a plain-text delta format (ADR 0017).
- `ObjectStore`: S3-compatible client with path-style `put`, `get`, `delete` and `presigned_get_url`.
- `sigv4`: AWS Signature Version 4 signing and presigning, as pure functions (ADR 0004).
- Integration tests for Postgres, SQLite and the object store.
