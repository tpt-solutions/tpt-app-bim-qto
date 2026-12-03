# Changelog

All notable changes to `tpt-app-bim-qto-rules` are recorded here.

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the crate uses [Semantic Versioning](https://semver.org/spec/v2.0.0.html). The crate is not published (`publish = false`), so no version has been released yet.

## [Unreleased]

### Added

- Rule set JSON format with `standard`, `target`, `category` and `waste` (ADR 0008).
- `parse`, `to_json`, `parse_document` and `document_json`.
- `RuleSet`, `Rule`, `Standard`, `Target` and `Document` types.
- Validation with `RuleError::Malformed` and `RuleError::Invalid`, the latter carrying one `Violation` per problem with its JSON path.
- Limits: 500 rules per set, 100 characters per category, 200 characters per document name.
- `to_quantity_rules` and `waste_for`, mapping rules onto `tpt-c-quantities`.
- `takeoff::run`, which measures a `tpt_c_model::Project` and returns `Measurement` values in SI base units.
