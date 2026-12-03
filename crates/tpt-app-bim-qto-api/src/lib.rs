// SPDX-License-Identifier: MIT OR Apache-2.0
//! HTTP gateway for tpt-app-bim-qto.
//!
//! Routing is a plain match on method and path (ADR 0004: hyper directly, no axum).
//! This crate holds no domain logic. Measurement and quantity logic lives in tpt-construction.

use std::collections::BTreeMap;

pub mod ingest;
pub mod payload;
pub mod takeoff_status;

use bytes::Bytes;
use http::{header, Method, Request, Response, StatusCode};
use http_body_util::Full;
use tpt_app_bim_qto_auth::{bearer_token, Validator};

/// Liveness probe. Returns 200 with `{"status":"ok"}`.
pub const HEALTH_PATH: &str = "/health";

/// Routes requests. Holds the JWT validator; `None` means auth is not configured,
/// so every protected route fails closed with 401.
#[derive(Debug, Clone)]
pub struct Gateway {
    validator: Option<Validator>,
}

/// Authenticated identity route: returns the caller's subject and tenant.
pub const ME_PATH: &str = "/api/v1/me";

impl Gateway {
    pub fn new(validator: Option<Validator>) -> Self {
        Self { validator }
    }

    /// Route a request. `now` is seconds since the Unix epoch, passed in so tests are
    /// deterministic. The body type is generic so the router can be tested without a
    /// live connection.
    pub fn handle<B>(&self, req: &Request<B>, now: u64) -> Response<Full<Bytes>> {
        match (req.method(), req.uri().path()) {
            (&Method::GET, HEALTH_PATH) => json(StatusCode::OK, health_body()),
            (_, HEALTH_PATH) => error(
                StatusCode::METHOD_NOT_ALLOWED,
                "method_not_allowed",
                "use GET on /health",
            ),
            (&Method::GET, ME_PATH) => self.me(req, now),
            (_, ME_PATH) => error(
                StatusCode::METHOD_NOT_ALLOWED,
                "method_not_allowed",
                "use GET on /api/v1/me",
            ),
            _ => error(
                StatusCode::NOT_FOUND,
                "not_found",
                "no route matches this path",
            ),
        }
    }

    fn me<B>(&self, req: &Request<B>, now: u64) -> Response<Full<Bytes>> {
        let unauthorized = || {
            error(
                StatusCode::UNAUTHORIZED,
                "unauthorized",
                "a valid bearer token is required",
            )
        };
        let Some(validator) = &self.validator else {
            return unauthorized();
        };
        let token = req
            .headers()
            .get(header::AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .and_then(bearer_token);
        let Some(token) = token else {
            return unauthorized();
        };
        match validator.verify(token, now) {
            Ok(claims) => {
                let mut body = BTreeMap::new();
                body.insert("sub".to_owned(), claims.sub);
                body.insert("tenant_id".to_owned(), claims.tenant_id);
                json(StatusCode::OK, to_json(&body))
            }
            Err(_) => unauthorized(),
        }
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

    fn gw() -> Gateway {
        Gateway::new(None)
    }

    fn get(path: &str) -> Request<()> {
        Request::builder()
            .method(Method::GET)
            .uri(path)
            .body(())
            .expect("valid request")
    }

    #[test]
    fn health_returns_ok_json() {
        let res = gw().handle(&get("/health"), 0);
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
        assert_eq!(
            gw().handle(&req, 0).status(),
            StatusCode::METHOD_NOT_ALLOWED
        );
    }

    #[test]
    fn unknown_path_is_404_with_envelope() {
        let res = gw().handle(&get("/nope"), 0);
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

    mod auth {
        use super::*;
        use http_body_util::BodyExt;
        use tpt_app_bim_qto_auth::{sign_hs256, Validator};

        const SECRET: &[u8] = b"test-secret-not-for-production";
        const NOW: u64 = 1_000;

        fn token(payload: &str) -> String {
            sign_hs256(payload, SECRET)
        }

        fn me(auth: Option<&str>, method: Method) -> Response<Full<Bytes>> {
            let mut b = Request::builder().method(method).uri(ME_PATH);
            if let Some(a) = auth {
                b = b.header(header::AUTHORIZATION, a);
            }
            let gateway = Gateway::new(Some(Validator::new(SECRET).with_issuer("idp")));
            gateway.handle(&b.body(()).expect("req"), NOW)
        }

        async fn body_of(res: Response<Full<Bytes>>) -> String {
            let bytes = res
                .into_body()
                .collect()
                .await
                .expect("infallible")
                .to_bytes();
            String::from_utf8(bytes.to_vec()).expect("utf8")
        }

        #[tokio::test]
        async fn valid_token_returns_identity() {
            let t =
                token(r#"{"sub":"user-1","tenant_id":"tenant-A","exp":2000000000,"iss":"idp"}"#);
            let res = me(Some(&format!("Bearer {t}")), Method::GET);
            assert_eq!(res.status(), StatusCode::OK);
            assert_eq!(
                body_of(res).await,
                r#"{"sub":"user-1","tenant_id":"tenant-A"}"#
            );
        }

        #[tokio::test]
        async fn missing_header_is_401() {
            let res = me(None, Method::GET);
            assert_eq!(res.status(), StatusCode::UNAUTHORIZED);
            assert!(body_of(res).await.contains("unauthorized"));
        }

        #[tokio::test]
        async fn non_bearer_scheme_is_401() {
            let t = token(r#"{"sub":"u","tenant_id":"t","exp":2000000000,"iss":"idp"}"#);
            assert_eq!(
                me(Some(&format!("Basic {t}")), Method::GET).status(),
                StatusCode::UNAUTHORIZED
            );
        }

        #[tokio::test]
        async fn expired_or_wrong_issuer_is_401() {
            let expired = token(r#"{"sub":"u","tenant_id":"t","exp":500,"iss":"idp"}"#);
            assert_eq!(
                me(Some(&format!("Bearer {expired}")), Method::GET).status(),
                StatusCode::UNAUTHORIZED
            );
            let wrong_iss = token(r#"{"sub":"u","tenant_id":"t","exp":2000000000,"iss":"other"}"#);
            assert_eq!(
                me(Some(&format!("Bearer {wrong_iss}")), Method::GET).status(),
                StatusCode::UNAUTHORIZED
            );
        }

        #[tokio::test]
        async fn unconfigured_auth_fails_closed() {
            let t = token(r#"{"sub":"u","tenant_id":"t","exp":2000000000,"iss":"idp"}"#);
            let req = Request::builder()
                .method(Method::GET)
                .uri(ME_PATH)
                .header(header::AUTHORIZATION, format!("Bearer {t}"))
                .body(())
                .expect("req");
            assert_eq!(
                Gateway::new(None).handle(&req, NOW).status(),
                StatusCode::UNAUTHORIZED
            );
        }

        #[tokio::test]
        async fn me_rejects_other_methods() {
            assert_eq!(
                me(None, Method::POST).status(),
                StatusCode::METHOD_NOT_ALLOWED
            );
        }
    }
}
