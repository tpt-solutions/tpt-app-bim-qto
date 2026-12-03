// SPDX-License-Identifier: MIT OR Apache-2.0
//! HTTP gateway for tpt-app-bim-qto.
//!
//! Routing is a plain match on method and path (ADR 0004: hyper directly, no axum).
//! This crate holds no domain logic. Measurement and quantity logic lives in tpt-construction.

use std::collections::BTreeMap;

pub mod payload;

use bytes::Bytes;
use http::{header, Method, Request, Response, StatusCode};
use http_body_util::Full;

/// Liveness probe. Returns 200 with `{"status":"ok"}`.
pub const HEALTH_PATH: &str = "/health";

/// Route a request to its handler. The body type is generic so the router can be
/// tested without a live connection.
pub fn route<B>(req: &Request<B>) -> Response<Full<Bytes>> {
    match (req.method(), req.uri().path()) {
        (&Method::GET, HEALTH_PATH) => json(StatusCode::OK, health_body()),
        (_, HEALTH_PATH) => error(
            StatusCode::METHOD_NOT_ALLOWED,
            "method_not_allowed",
            "use GET on /health",
        ),
        _ => error(
            StatusCode::NOT_FOUND,
            "not_found",
            "no route matches this path",
        ),
    }
}

/// The JSON error envelope used by every non-2xx response:
/// `{"error":{"code":"...","message":"..."}}`.
pub fn error_body(code: &str, message: &str) -> String {
    let mut inner = BTreeMap::new();
    inner.insert("code".to_owned(), code.to_owned());
    inner.insert("message".to_owned(), message.to_owned());
    let mut outer = BTreeMap::new();
    outer.insert("error".to_owned(), inner);
    to_json(&outer)
}

fn health_body() -> String {
    let mut body = BTreeMap::new();
    body.insert("status".to_owned(), "ok".to_owned());
    to_json(&body)
}

fn to_json<T: nanojson::Serialize>(value: &T) -> String {
    // Serializing string maps cannot fail; the fallback keeps the envelope valid JSON anyway.
    nanojson::stringify(value).unwrap_or_else(|_| {
        r#"{"error":{"code":"internal","message":"serialization failed"}}"#.to_owned()
    })
}

fn json(status: StatusCode, body: String) -> Response<Full<Bytes>> {
    Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, "application/json")
        .body(Full::new(Bytes::from(body)))
        .unwrap_or_else(|_| Response::new(Full::new(Bytes::new())))
}

fn error(status: StatusCode, code: &str, message: &str) -> Response<Full<Bytes>> {
    json(status, error_body(code, message))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn get(path: &str) -> Request<()> {
        Request::builder()
            .method(Method::GET)
            .uri(path)
            .body(())
            .expect("valid request")
    }

    #[test]
    fn health_returns_ok_json() {
        let res = route(&get("/health"));
        assert_eq!(res.status(), StatusCode::OK);
        assert_eq!(res.headers()[header::CONTENT_TYPE], "application/json");
    }

    #[test]
    fn health_body_is_exact() {
        assert_eq!(health_body(), r#"{"status":"ok"}"#);
    }

    #[test]
    fn health_rejects_other_methods() {
        let req = Request::builder()
            .method(Method::POST)
            .uri("/health")
            .body(())
            .expect("valid request");
        assert_eq!(route(&req).status(), StatusCode::METHOD_NOT_ALLOWED);
    }

    #[test]
    fn unknown_path_is_404_with_envelope() {
        let res = route(&get("/nope"));
        assert_eq!(res.status(), StatusCode::NOT_FOUND);
        assert_eq!(
            error_body("not_found", "x"),
            r#"{"error":{"code":"not_found","message":"x"}}"#
        );
    }

    #[test]
    fn error_body_escapes_quotes() {
        let body = error_body("bad", r#"say "hi""#);
        assert!(body.contains(r#"say \"hi\""#), "got {body}");
    }
}
