# Changelog

All notable changes to `tpt-app-bim-qto-server` are recorded here.

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the crate uses [Semantic Versioning](https://semver.org/spec/v2.0.0.html). The crate is not published (`publish = false`), so no version has been released yet.

## [Unreleased]

### Added

- `tpt-app-bim-qto-server` binary that serves the gateway over hyper.
- Configuration from `TPT_*` environment variables: bind address, shutdown grace, JWT settings, database URL, in-memory store, and S3 settings for model ingestion and exports.
- JSON-per-line logging on stdout.
- Graceful shutdown on Ctrl-C and SIGTERM, with a drain window.
- Degraded startup: unset optional configuration makes the affected routes return 401 or 503, and does not stop the process.
