# Changelog

All notable changes to `tpt-app-bim-qto-wasm` are recorded here.

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the crate uses [Semantic Versioning](https://semver.org/spec/v2.0.0.html). The crate is not published (`publish = false`), so no version has been released yet.

## [Unreleased]

### Added

- `validate_rule_document`, which checks a named rule-set document with the same code as the API. It returns `ok`, `malformed` or `invalid` results in JSON.
- `standards`, `targets` and `limits`, which list the values the rule builder needs.
- `cdylib` and `rlib` crate types for `wasm32-unknown-unknown`.
