// SPDX-License-Identifier: MIT OR Apache-2.0
//! Persistence adapters for tpt-app-bim-qto.
//!
//! - `sigv4`: AWS Signature Version 4 request signing (ADR 0004). Pure functions.
//! - `object_store`: S3-compatible object client over hyper (ADR 0004). Plain HTTP only.
//!
//! - `edge_sync`: quantity overrides merged by LWW registers, with a text delta format (ADR 0017).
//! - `sqlite`: SQLite implementation of `Repo` for the edge store (ADR 0017).
//! - `postgres`: pooled Postgres implementation of the gateway's `Repo`, with the tenant
//!   set per transaction for RLS (ADR 0006). Migrations live in `migrations/` and are
//!   checked by `scripts/check-migrations.sh`.

pub mod edge_sync;
pub mod local_blobs;
pub mod object_store;
pub mod postgres;
pub mod sigv4;
pub mod sqlite;
