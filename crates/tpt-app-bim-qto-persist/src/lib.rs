// SPDX-License-Identifier: MIT OR Apache-2.0
//! Persistence adapters for tpt-app-bim-qto.
//!
//! - `sigv4`: AWS Signature Version 4 request signing (ADR 0004). Pure functions.
//! - `object_store`: S3-compatible object client over hyper (ADR 0004). Plain HTTP only.
//!
//! The Postgres adapter is not written yet. Migrations live in `migrations/` and are
//! checked by `scripts/check-migrations.sh`.

pub mod object_store;
pub mod sigv4;
