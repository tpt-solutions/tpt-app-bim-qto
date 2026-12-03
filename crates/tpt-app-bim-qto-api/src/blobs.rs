// SPDX-License-Identifier: MIT OR Apache-2.0
//! Source of neutral-model bytes (spec §10): the object store, in production.
//!
//! The gateway depends on this trait, not on the persist crate, so the api crate stays
//! free of the S3 client. The server supplies the S3-backed implementation.

use std::future::Future;

use bytes::Bytes;

/// Why a blob could not be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BlobError {
    /// No object store is configured.
    NotConfigured,
    /// The object does not exist.
    NotFound,
    /// The object is larger than the reader's limit.
    TooLarge,
    /// The store failed for another reason.
    Failed(String),
}

/// Reads and writes objects by bucket and key.
///
/// `put` and `presign_get` have defaults that report [`BlobError::NotConfigured`], so a
/// read-only source only implements `fetch`.
pub trait BlobSource: Send + Sync {
    fn fetch(
        &self,
        bucket: &str,
        key: &str,
    ) -> impl Future<Output = Result<Bytes, BlobError>> + Send;

    /// Store `body` under `bucket/key`, replacing any object there.
    fn put(
        &self,
        _bucket: &str,
        _key: &str,
        _body: Bytes,
    ) -> impl Future<Output = Result<(), BlobError>> + Send {
        async { Err(BlobError::NotConfigured) }
    }

    /// A time-limited GET URL for `bucket/key`, valid `expires_secs` after `now` (Unix seconds).
    fn presign_get(
        &self,
        _bucket: &str,
        _key: &str,
        _expires_secs: u64,
        _now: u64,
    ) -> Result<String, BlobError> {
        Err(BlobError::NotConfigured)
    }
}

/// Source for servers with no object store configured. Every fetch fails with
/// [`BlobError::NotConfigured`].
#[derive(Debug, Clone, Copy, Default)]
pub struct NoBlobs;

impl BlobSource for NoBlobs {
    async fn fetch(&self, _: &str, _: &str) -> Result<Bytes, BlobError> {
        Err(BlobError::NotConfigured)
    }
}
