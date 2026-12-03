// SPDX-License-Identifier: MIT OR Apache-2.0
//! Neutral-model ingestion (spec §7, §10).
//!
//! This module is the only place in the app that deserializes with serde. It turns
//! neutral-model bytes from object storage into a `tpt-c-model::Project`, under the
//! exception in ADR 0012. The app never interprets the model itself: geometry,
//! classification and quantities stay in tpt-construction.

use std::fmt;

use tpt_c_model::Project;

/// Largest neutral model accepted, in bytes. Bigger input is rejected before parsing.
pub const MAX_NEUTRAL_MODEL_BYTES: usize = 64 * 1024 * 1024;

/// Why an ingestion request was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IngestError {
    /// The key is not `s3://bucket/key`, or names a path that escapes the bucket.
    BadKey(String),
    /// The model is larger than [`MAX_NEUTRAL_MODEL_BYTES`].
    TooLarge { size: usize, max: usize },
    /// The bytes are not valid JSON for `tpt-c-model::Project`.
    Malformed(String),
}

impl fmt::Display for IngestError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            IngestError::BadKey(why) => write!(f, "neutral_model_key: {why}"),
            IngestError::TooLarge { size, max } => {
                write!(f, "neutral model is {size} bytes; the limit is {max}")
            }
            IngestError::Malformed(why) => write!(f, "neutral model is not valid: {why}"),
        }
    }
}

impl std::error::Error for IngestError {}

/// Split `s3://bucket/key` into `(bucket, key)`.
///
/// Rules: the scheme is exactly `s3://`, the bucket is non-empty and has no `/`, the key
/// is non-empty, and no key segment is `.` or `..`.
pub fn parse_s3_key(uri: &str) -> Result<(String, String), IngestError> {
    let rest = uri
        .strip_prefix("s3://")
        .ok_or_else(|| IngestError::BadKey("must start with s3://".into()))?;
    let (bucket, key) = rest
        .split_once('/')
        .ok_or_else(|| IngestError::BadKey("expected s3://bucket/key".into()))?;
    if bucket.is_empty() || bucket.chars().any(char::is_whitespace) {
        return Err(IngestError::BadKey(
            "bucket name is empty or has whitespace".into(),
        ));
    }
    if key.is_empty() {
        return Err(IngestError::BadKey("object key is empty".into()));
    }
    if key.split('/').any(|seg| seg == "." || seg == "..") {
        return Err(IngestError::BadKey(
            "object key may not contain . or .. segments".into(),
        ));
    }
    Ok((bucket.to_owned(), key.to_owned()))
}

/// Parse neutral-model bytes into a `Project`. Size is checked first, so an oversized
/// body is never parsed.
pub fn parse_neutral_model(bytes: &[u8]) -> Result<Project, IngestError> {
    if bytes.len() > MAX_NEUTRAL_MODEL_BYTES {
        return Err(IngestError::TooLarge {
            size: bytes.len(),
            max: MAX_NEUTRAL_MODEL_BYTES,
        });
    }
    serde_json::from_slice::<Project>(bytes).map_err(|e| IngestError::Malformed(e.to_string()))
}

/// Serialized mock neutral model, for tests in other modules. Serde stays confined to this file.
#[cfg(test)]
pub(crate) fn mock_neutral_model_bytes(elements: usize, storeys: usize) -> Vec<u8> {
    let project = tpt_c_model::mock::mock_project(elements, storeys);
    serde_json::to_vec(&project).expect("serialize fixture")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_a_mock_project() {
        let original = tpt_c_model::mock::mock_project(12, 3);
        let bytes = serde_json::to_vec(&original).expect("serialize");
        let parsed = parse_neutral_model(&bytes).expect("parse");
        assert_eq!(parsed, original);
    }

    #[test]
    fn rejects_oversize_before_parsing() {
        let big = vec![b' '; MAX_NEUTRAL_MODEL_BYTES + 1];
        assert_eq!(
            parse_neutral_model(&big),
            Err(IngestError::TooLarge {
                size: MAX_NEUTRAL_MODEL_BYTES + 1,
                max: MAX_NEUTRAL_MODEL_BYTES,
            })
        );
    }

    #[test]
    fn rejects_malformed_json_and_wrong_shape() {
        assert!(matches!(
            parse_neutral_model(b"{not json"),
            Err(IngestError::Malformed(_))
        ));
        assert!(matches!(
            parse_neutral_model(b"{}"),
            Err(IngestError::Malformed(_))
        ));
        assert!(matches!(
            parse_neutral_model(b"[1,2,3]"),
            Err(IngestError::Malformed(_))
        ));
    }

    #[test]
    fn parses_valid_s3_keys() {
        assert_eq!(
            parse_s3_key("s3://bucket/project-123/model-456.json"),
            Ok(("bucket".into(), "project-123/model-456.json".into()))
        );
        assert_eq!(
            parse_s3_key("s3://models/a b/c.json").map(|(_, k)| k),
            Ok("a b/c.json".into())
        );
    }

    #[test]
    fn rejects_bad_s3_keys() {
        for bad in [
            "https://bucket/key",
            "s3://",
            "s3://bucket",
            "s3://bucket/",
            "s3:///key",
            "s3://bu cket/key",
            "s3://bucket/../etc/passwd",
            "s3://bucket/a/./b",
        ] {
            assert!(
                matches!(parse_s3_key(bad), Err(IngestError::BadKey(_))),
                "accepted {bad}"
            );
        }
    }
}
