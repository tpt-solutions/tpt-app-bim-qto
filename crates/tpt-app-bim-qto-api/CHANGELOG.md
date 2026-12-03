# Changelog

All notable changes to `tpt-app-bim-qto-api` are recorded here.

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the crate uses [Semantic Versioning](https://semver.org/spec/v2.0.0.html). The crate is not published (`publish = false`), so no version has been released yet.

## [Unreleased]

### Added

- hyper-based gateway with hand-written routing (`Gateway`, `handle`) for `/health`, `/api/v1/me`, projects, models, rule sets, takeoffs, takeoff audit, takeoff comparison and takeoff export.
- JWT check on every route except `/health`. Tenant-scoped lookups return 404 for other tenants' resources, the same as for missing ones.
- `Repo` trait with `InMemoryRepo` and `UnavailableRepo`.
- `BlobSource` trait and `NoBlobs` for neutral-model bytes.
- Neutral-model ingestion (`parse_neutral_model`, `parse_s3_key`) with a 64 MiB limit. This is the only serde user in the crate (ADR 0012).
- Takeoff status state machine: `pending`, `running`, `completed`, `failed`, with explicit `retry()`.
- Takeoff comparison by `(element_id, unit)`.
- CSV and XLSX quantity export, written to bytes (ADR 0016).
- Quantity and resource payloads with unit and provenance. No money, rate or currency fields.
- Strict JSON parsing with `nanojson`. Request bodies are capped at 64 KiB.
