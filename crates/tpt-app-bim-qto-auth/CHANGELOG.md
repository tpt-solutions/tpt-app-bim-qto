# Changelog

All notable changes to `tpt-app-bim-qto-auth` are recorded here.

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the crate uses [Semantic Versioning](https://semver.org/spec/v2.0.0.html). The crate is not published (`publish = false`), so no version has been released yet.

## [Unreleased]

### Added

- `Validator` for HS256 tokens, with optional issuer and audience checks.
- `Claims` with `sub`, `tenant_id`, `exp` and `iss`.
- `AuthError` with one variant per rejection reason.
- `bearer_token` for `Authorization: Bearer` headers.
- `sign_hs256` for tests and local tooling.
- `b64url_encode` and `b64url_decode`.
- Tokens over 8 KiB are rejected before decoding (`MAX_TOKEN_LEN`).
