// SPDX-License-Identifier: MIT OR Apache-2.0
//! AWS Signature Version 4 request signing for S3-compatible object storage
//! (MinIO and AWS S3). Ported from tpt-app-bim (same owner); ADR 0004.
//!
//! Pure functions: no I/O and no clock. The caller supplies the timestamp, so
//! results are deterministic and testable.

use std::fmt;

use hmac::{Hmac, Mac};
use sha2::{Digest, Sha256};

type HmacSha256 = Hmac<Sha256>;

/// SHA-256 of the empty string. Use as the payload hash for bodiless requests.
pub const EMPTY_PAYLOAD_SHA256: &str =
    "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";

/// Access key pair. The secret is never printed by `Debug`.
#[derive(Clone)]
pub struct Credentials {
    access_key: String,
    secret_key: String,
}

impl Credentials {
    pub fn new(access_key: impl Into<String>, secret_key: impl Into<String>) -> Self {
        Self {
            access_key: access_key.into(),
            secret_key: secret_key.into(),
        }
    }

    pub fn access_key(&self) -> &str {
        &self.access_key
    }
}

impl fmt::Debug for Credentials {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Credentials")
            .field("access_key", &self.access_key)
            .field("secret_key", &"<redacted>")
            .finish()
    }
}

/// One request to sign.
#[derive(Debug, Clone, Copy)]
pub struct SignRequest<'a> {
    pub method: &'a str,
    pub host: &'a str,
    /// Path, already URI-encoded (see [`uri_encode`] with `encode_slash = false`).
    pub path: &'a str,
    /// Query pairs, already URI-encoded. Sorted internally.
    pub query: &'a [(&'a str, &'a str)],
    /// Extra headers to sign. Names must be lowercase and values trimmed.
    /// `host`, `x-amz-date` and `x-amz-content-sha256` are added automatically.
    pub headers: &'a [(&'a str, &'a str)],
    /// Lowercase hex SHA-256 of the body, or `UNSIGNED-PAYLOAD`.
    pub payload_sha256: &'a str,
    /// Timestamp in `YYYYMMDDTHHMMSSZ` form.
    pub amz_date: &'a str,
    pub region: &'a str,
    pub service: &'a str,
}

/// Headers to attach to the outgoing request, plus the authorization value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Signed {
    pub authorization: String,
    pub amz_date: String,
    pub payload_sha256: String,
    pub signed_headers: String,
}

/// Errors for malformed inputs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SignError {
    /// `amz_date` is not `YYYYMMDDTHHMMSSZ`.
    BadTimestamp,
    /// Presigned URL lifetime is 0 or more than 7 days (604800 seconds).
    BadExpiry,
}

impl fmt::Display for SignError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SignError::BadTimestamp => write!(f, "amz_date must be YYYYMMDDTHHMMSSZ"),
            SignError::BadExpiry => write!(f, "presigned URL expiry must be 1 to 604800 seconds"),
        }
    }
}

impl std::error::Error for SignError {}

/// Sign a request. Returns the headers to send alongside the original request.
pub fn sign(creds: &Credentials, req: &SignRequest<'_>) -> Result<Signed, SignError> {
    if !is_amz_date(req.amz_date) {
        return Err(SignError::BadTimestamp);
    }
    let date = &req.amz_date[..8];

    let mut headers: Vec<(String, String)> = vec![
        ("host".to_string(), req.host.trim().to_string()),
        (
            "x-amz-content-sha256".to_string(),
            req.payload_sha256.to_string(),
        ),
        ("x-amz-date".to_string(), req.amz_date.to_string()),
    ];
    for (name, value) in req.headers {
        headers.push((name.to_string(), value.trim().to_string()));
    }
    headers.sort_by(|a, b| a.0.cmp(&b.0));

    let canonical_headers: String = headers.iter().map(|(k, v)| format!("{k}:{v}\n")).collect();
    let signed_headers: String = headers
        .iter()
        .map(|(k, _)| k.as_str())
        .collect::<Vec<_>>()
        .join(";");

    let canonical_request = format!(
        "{method}\n{path}\n{query}\n{headers}\n{signed}\n{payload}",
        method = req.method,
        path = req.path,
        query = canonical_query(req.query),
        headers = canonical_headers,
        signed = signed_headers,
        payload = req.payload_sha256,
    );

    let scope = format!("{date}/{}/{}/aws4_request", req.region, req.service);
    let string_to_sign = format!(
        "AWS4-HMAC-SHA256\n{}\n{scope}\n{}",
        req.amz_date,
        hex(&sha256(canonical_request.as_bytes())),
    );

    let key = signing_key(&creds.secret_key, date, req.region, req.service);
    let signature = hex(&hmac(&key, string_to_sign.as_bytes()));

    Ok(Signed {
        authorization: format!(
            "AWS4-HMAC-SHA256 Credential={}/{scope}, SignedHeaders={signed_headers}, Signature={signature}",
            creds.access_key,
        ),
        amz_date: req.amz_date.to_string(),
        payload_sha256: req.payload_sha256.to_string(),
        signed_headers,
    })
}

/// One request to presign. The payload is always `UNSIGNED-PAYLOAD`, as in browser-style URLs.
#[derive(Debug, Clone, Copy)]
pub struct PresignRequest<'a> {
    pub method: &'a str,
    pub host: &'a str,
    /// Path, already URI-encoded.
    pub path: &'a str,
    /// Lifetime in seconds, 1 to 604800.
    pub expires_secs: u64,
    /// Timestamp in `YYYYMMDDTHHMMSSZ` form.
    pub amz_date: &'a str,
    pub region: &'a str,
    pub service: &'a str,
}

/// Build the query string of a presigned URL (without the leading `?`).
/// Includes `X-Amz-Signature`, so the result can be appended to `https://host/path?`.
pub fn presign(creds: &Credentials, req: &PresignRequest<'_>) -> Result<String, SignError> {
    if !is_amz_date(req.amz_date) {
        return Err(SignError::BadTimestamp);
    }
    if req.expires_secs == 0 || req.expires_secs > 604_800 {
        return Err(SignError::BadExpiry);
    }
    let date = &req.amz_date[..8];
    let scope = format!("{date}/{}/{}/aws4_request", req.region, req.service);
    let credential = format!("{}/{scope}", creds.access_key);

    let mut query: Vec<(String, String)> = vec![
        ("X-Amz-Algorithm".into(), "AWS4-HMAC-SHA256".into()),
        ("X-Amz-Credential".into(), uri_encode(&credential, true)),
        ("X-Amz-Date".into(), req.amz_date.into()),
        ("X-Amz-Expires".into(), req.expires_secs.to_string()),
        ("X-Amz-SignedHeaders".into(), "host".into()),
    ];
    query.sort();
    let canonical_query = query
        .iter()
        .map(|(k, v)| format!("{k}={v}"))
        .collect::<Vec<_>>()
        .join("&");

    let canonical_request = format!(
        "{}
{}
{}
host:{}

host
UNSIGNED-PAYLOAD",
        req.method,
        req.path,
        canonical_query,
        req.host.trim(),
    );
    let string_to_sign = format!(
        "AWS4-HMAC-SHA256
{}
{scope}
{}",
        req.amz_date,
        hex(&sha256(canonical_request.as_bytes())),
    );
    let key = signing_key(&creds.secret_key, date, req.region, req.service);
    let signature = hex(&hmac(&key, string_to_sign.as_bytes()));
    Ok(format!("{canonical_query}&X-Amz-Signature={signature}"))
}

/// URI-encode per SigV4: unreserved characters pass through, all others become
/// `%XX` with uppercase hex. Set `encode_slash` to `false` for path encoding.
pub fn uri_encode(input: &str, encode_slash: bool) -> String {
    let mut out = String::with_capacity(input.len());
    for &b in input.as_bytes() {
        let unreserved = b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~');
        if unreserved || (b == b'/' && !encode_slash) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// Lowercase hex SHA-256 of `data`.
pub fn sha256_hex(data: &[u8]) -> String {
    hex(&sha256(data))
}

fn canonical_query(query: &[(&str, &str)]) -> String {
    let mut pairs: Vec<(&str, &str)> = query.to_vec();
    pairs.sort();
    pairs
        .iter()
        .map(|(k, v)| format!("{k}={v}"))
        .collect::<Vec<_>>()
        .join("&")
}

fn is_amz_date(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 16
        && b[8] == b'T'
        && b[15] == b'Z'
        && b[..8].iter().all(u8::is_ascii_digit)
        && b[9..15].iter().all(u8::is_ascii_digit)
}

fn signing_key(secret: &str, date: &str, region: &str, service: &str) -> Vec<u8> {
    let k_date = hmac(format!("AWS4{secret}").as_bytes(), date.as_bytes());
    let k_region = hmac(&k_date, region.as_bytes());
    let k_service = hmac(&k_region, service.as_bytes());
    hmac(&k_service, b"aws4_request")
}

fn hmac(key: &[u8], msg: &[u8]) -> Vec<u8> {
    // HMAC accepts keys of any length, so this cannot fail.
    let mut mac = HmacSha256::new_from_slice(key).expect("HMAC accepts any key length");
    mac.update(msg);
    mac.finalize().into_bytes().to_vec()
}

fn sha256(data: &[u8]) -> Vec<u8> {
    Sha256::digest(data).to_vec()
}

fn hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(DIGITS[(b >> 4) as usize] as char);
        out.push(DIGITS[(b & 0x0f) as usize] as char);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    // AWS documentation example: "GET Object" with a Range header.
    // https://docs.aws.amazon.com/AmazonS3/latest/API/sig-v4-header-based-auth.html
    const EXAMPLE_KEY: &str = "AKIAIOSFODNN7EXAMPLE";
    const EXAMPLE_SECRET: &str = "wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLEKEY";

    fn example_request() -> Signed {
        let creds = Credentials::new(EXAMPLE_KEY, EXAMPLE_SECRET);
        let req = SignRequest {
            method: "GET",
            host: "examplebucket.s3.amazonaws.com",
            path: "/test.txt",
            query: &[],
            headers: &[("range", "bytes=0-9")],
            payload_sha256: EMPTY_PAYLOAD_SHA256,
            amz_date: "20130524T000000Z",
            region: "us-east-1",
            service: "s3",
        };
        sign(&creds, &req).expect("valid inputs")
    }

    #[test]
    fn matches_aws_documented_signature() {
        let signed = example_request();
        assert_eq!(
            signed.signed_headers,
            "host;range;x-amz-content-sha256;x-amz-date"
        );
        assert!(signed.authorization.ends_with(
            "Signature=f0e8bdb87c964420e857bd35b5d6ed310bd44f0170aba48dd91039c6036bdb41"
        ));
        assert!(signed.authorization.starts_with(
            "AWS4-HMAC-SHA256 Credential=AKIAIOSFODNN7EXAMPLE/20130524/us-east-1/s3/aws4_request,"
        ));
    }

    #[test]
    fn query_order_does_not_change_signature() {
        let creds = Credentials::new(EXAMPLE_KEY, EXAMPLE_SECRET);
        let base = SignRequest {
            method: "GET",
            host: "h",
            path: "/b",
            query: &[("b", "2"), ("a", "1")],
            headers: &[],
            payload_sha256: EMPTY_PAYLOAD_SHA256,
            amz_date: "20130524T000000Z",
            region: "us-east-1",
            service: "s3",
        };
        let reordered = SignRequest {
            query: &[("a", "1"), ("b", "2")],
            ..base
        };
        assert_eq!(
            sign(&creds, &base).unwrap().authorization,
            sign(&creds, &reordered).unwrap().authorization
        );
    }

    #[test]
    fn rejects_malformed_timestamp() {
        let creds = Credentials::new(EXAMPLE_KEY, EXAMPLE_SECRET);
        let req = SignRequest {
            method: "GET",
            host: "h",
            path: "/",
            query: &[],
            headers: &[],
            payload_sha256: EMPTY_PAYLOAD_SHA256,
            amz_date: "2013-05-24T00:00:00Z",
            region: "us-east-1",
            service: "s3",
        };
        assert_eq!(sign(&creds, &req), Err(SignError::BadTimestamp));
    }

    #[test]
    fn debug_redacts_secret() {
        let creds = Credentials::new(EXAMPLE_KEY, EXAMPLE_SECRET);
        let shown = format!("{creds:?}");
        assert!(shown.contains(EXAMPLE_KEY));
        assert!(!shown.contains(EXAMPLE_SECRET));
        assert!(shown.contains("<redacted>"));
    }

    #[test]
    fn uri_encoding() {
        assert_eq!(uri_encode("a b/c", false), "a%20b/c");
        assert_eq!(uri_encode("a b/c", true), "a%20b%2Fc");
        assert_eq!(uri_encode("A-z_0.9~", true), "A-z_0.9~");
        assert_eq!(uri_encode("é", true), "%C3%A9");
    }

    #[test]
    fn presign_matches_aws_documented_url() {
        // AWS documented presigned GET for examplebucket/test.txt, valid 86400 seconds.
        // https://docs.aws.amazon.com/AmazonS3/latest/API/sigv4-query-string-auth.html
        let creds = Credentials::new(EXAMPLE_KEY, EXAMPLE_SECRET);
        let query = presign(
            &creds,
            &PresignRequest {
                method: "GET",
                host: "examplebucket.s3.amazonaws.com",
                path: "/test.txt",
                expires_secs: 86_400,
                amz_date: "20130524T000000Z",
                region: "us-east-1",
                service: "s3",
            },
        )
        .expect("valid inputs");
        assert_eq!(
            query,
            concat!(
                "X-Amz-Algorithm=AWS4-HMAC-SHA256",
                "&X-Amz-Credential=AKIAIOSFODNN7EXAMPLE%2F20130524%2Fus-east-1%2Fs3%2Faws4_request",
                "&X-Amz-Date=20130524T000000Z&X-Amz-Expires=86400&X-Amz-SignedHeaders=host",
                "&X-Amz-Signature=aeeed9bbccd4d02ee5c0109b86d86835f995330da4c265957d157751f604d404",
            )
        );
    }

    #[test]
    fn presign_rejects_bad_expiry() {
        let creds = Credentials::new(EXAMPLE_KEY, EXAMPLE_SECRET);
        let mk = |expires_secs| PresignRequest {
            method: "GET",
            host: "h",
            path: "/",
            expires_secs,
            amz_date: "20130524T000000Z",
            region: "us-east-1",
            service: "s3",
        };
        assert_eq!(presign(&creds, &mk(0)), Err(SignError::BadExpiry));
        assert_eq!(presign(&creds, &mk(604_801)), Err(SignError::BadExpiry));
        assert!(presign(&creds, &mk(604_800)).is_ok());
    }

    #[test]
    fn empty_payload_hash_is_correct() {
        assert_eq!(sha256_hex(b""), EMPTY_PAYLOAD_SHA256);
    }
}
