// SPDX-License-Identifier: MIT OR Apache-2.0
//! Local-disk object store for single-user mode (ADR 0019).
//!
//! Objects live at `<root>/<bucket>/<key>`. Every bucket and key segment is checked before
//! it touches the disk, so no name can escape `root` (no `..`, no separators other than `/`,
//! no drive letters, no control characters). Writes go to a temporary file and are renamed
//! into place, so a reader never sees a half-written object.

use std::fs;
use std::io::{ErrorKind, Write as _};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use bytes::Bytes;
use tpt_app_bim_qto_api::blobs::{BlobError, BlobSource};

/// Largest object `fetch` returns, matching the S3 read cap for neutral models (ADR 0004).
pub const MAX_OBJECT_BYTES: u64 = 64 * 1024 * 1024;

/// Objects on local disk, under one root directory.
#[derive(Debug, Clone)]
pub struct LocalBlobs {
    root: PathBuf,
}

impl LocalBlobs {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    /// The root directory objects are stored under.
    pub fn root(&self) -> &Path {
        &self.root
    }

    fn path_for(&self, bucket: &str, key: &str) -> Result<PathBuf, BlobError> {
        if !valid_segment(bucket) {
            return Err(invalid_name());
        }
        let mut path = self.root.join(bucket);
        for part in key.split('/') {
            if !valid_segment(part) {
                return Err(invalid_name());
            }
            path.push(part);
        }
        Ok(path)
    }
}

/// A bucket name or one `/`-separated key segment that is safe to join onto a directory.
fn valid_segment(s: &str) -> bool {
    !s.is_empty()
        && s != "."
        && s != ".."
        && !s.contains(['/', '\\', ':'])
        && !s.chars().any(char::is_control)
}

fn invalid_name() -> BlobError {
    BlobError::Failed("invalid object name".to_owned())
}

fn store_failed() -> BlobError {
    BlobError::Failed("local store request failed".to_owned())
}

/// Write `body` to `path` through a temporary file in the same directory, then rename it.
fn write_atomic(path: &Path, body: &[u8]) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let tmp = path.with_file_name(format!("{name}.{nanos:x}.tmp"));
    let result = (|| {
        let mut file = fs::File::create(&tmp)?;
        file.write_all(body)?;
        file.sync_all()?;
        fs::rename(&tmp, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}

impl BlobSource for LocalBlobs {
    async fn fetch(&self, bucket: &str, key: &str) -> Result<Bytes, BlobError> {
        let path = self.path_for(bucket, key)?;
        let read = tokio::task::spawn_blocking(move || -> Result<Vec<u8>, BlobError> {
            let meta = fs::metadata(&path).map_err(|e| match e.kind() {
                ErrorKind::NotFound => BlobError::NotFound,
                _ => store_failed(),
            })?;
            if meta.len() > MAX_OBJECT_BYTES {
                return Err(BlobError::TooLarge);
            }
            fs::read(&path).map_err(|_| store_failed())
        });
        match read.await {
            Ok(Ok(bytes)) => Ok(Bytes::from(bytes)),
            Ok(Err(e)) => Err(e),
            Err(_) => Err(store_failed()),
        }
    }

    async fn put(&self, bucket: &str, key: &str, body: Bytes) -> Result<(), BlobError> {
        let path = self.path_for(bucket, key)?;
        let written = tokio::task::spawn_blocking(move || write_atomic(&path, &body)).await;
        match written {
            Ok(Ok(())) => Ok(()),
            _ => Err(store_failed()),
        }
    }

    /// A relative link to the server's local file route (`/api/v1/local-files/<bucket>/<key>`).
    /// Local links are not time-limited; the route serves only the local identity, on the
    /// loopback address (ADR 0019). `expires_secs` and `now` are ignored.
    fn presign_get(
        &self,
        bucket: &str,
        key: &str,
        _expires_secs: u64,
        _now: u64,
    ) -> Result<String, BlobError> {
        self.path_for(bucket, key)?;
        Ok(format!("/api/v1/local-files/{bucket}/{key}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        std::env::temp_dir().join(format!("tpt-local-blobs-{name}-{nanos:x}"))
    }

    #[tokio::test]
    async fn put_then_fetch_round_trips_and_creates_directories() {
        let root = scratch("round-trip");
        let store = LocalBlobs::new(&root);
        store
            .put(
                "exports",
                "exports/t1/p1/a.csv",
                Bytes::from_static(b"x,y\n1,2\n"),
            )
            .await
            .expect("put");
        let back = store
            .fetch("exports", "exports/t1/p1/a.csv")
            .await
            .expect("fetch");
        assert_eq!(&back[..], b"x,y\n1,2\n");
        assert!(root.join("exports/exports/t1/p1/a.csv").is_file());
        let _ = fs::remove_dir_all(&root);
    }

    #[tokio::test]
    async fn put_replaces_an_existing_object() {
        let root = scratch("replace");
        let store = LocalBlobs::new(&root);
        store
            .put("b", "k", Bytes::from_static(b"old"))
            .await
            .unwrap();
        store
            .put("b", "k", Bytes::from_static(b"new"))
            .await
            .unwrap();
        assert_eq!(&store.fetch("b", "k").await.unwrap()[..], b"new");
        let _ = fs::remove_dir_all(&root);
    }

    #[tokio::test]
    async fn missing_object_is_not_found() {
        let root = scratch("missing");
        let store = LocalBlobs::new(&root);
        assert_eq!(store.fetch("b", "nope").await, Err(BlobError::NotFound));
    }

    #[tokio::test]
    async fn names_that_could_escape_the_root_are_refused() {
        let root = scratch("escape");
        let store = LocalBlobs::new(&root);
        for (bucket, key) in [
            ("..", "k"),
            ("b", "../x"),
            ("b", "a/../../x"),
            ("b", "/etc/passwd"),
            ("b", "a//b"),
            ("b", "a\\b"),
            ("b", "C:x"),
            ("b", ""),
            ("", "k"),
        ] {
            assert_eq!(
                store.put(bucket, key, Bytes::from_static(b"x")).await,
                Err(invalid_name()),
                "put accepted {bucket:?} / {key:?}"
            );
            assert_eq!(store.fetch(bucket, key).await, Err(invalid_name()));
        }
        assert!(!root.exists(), "nothing was written for a refused name");
    }

    #[test]
    fn presign_is_a_local_route_and_checks_names() {
        let store = LocalBlobs::new("unused");
        assert_eq!(
            store
                .presign_get("exports", "exports/t1/p1/a.csv", 900, 0)
                .unwrap(),
            "/api/v1/local-files/exports/exports/t1/p1/a.csv"
        );
        assert!(store.presign_get("exports", "../a", 900, 0).is_err());
    }
}
