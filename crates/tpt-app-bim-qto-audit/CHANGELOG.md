# Changelog

All notable changes to `tpt-app-bim-qto-audit` are recorded here.

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the crate uses [Semantic Versioning](https://semver.org/spec/v2.0.0.html). The crate is not published (`publish = false`), so no version has been released yet.

## [Unreleased]

### Added

- `AuditKind` with `Created`, `Adjusted` and `Overridden`, and conversion to and from the `quantity_audit.event_type` values.
- `AuditEvent` with `created`, `adjusted` and `overridden` constructors, and `validate` for hand-built events.
- `AuditError` for empty ids or actors, missing or wrong old and new values, and non-finite values.
