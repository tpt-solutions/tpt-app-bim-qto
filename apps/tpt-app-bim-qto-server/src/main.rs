// SPDX-License-Identifier: MIT OR Apache-2.0
//! tpt-app-bim-qto-server: the unified backend binary.
//!
//! Configuration comes from the environment (ConfigMap in Kubernetes):
//! - `TPT_BIND_ADDR` — listen address, default `127.0.0.1:8080`
//! - `TPT_SHUTDOWN_GRACE_SECS` — drain window after SIGTERM, default `25`
//! - `TPT_JWT_SECRET` — HS256 shared secret. Unset means every protected route returns 401.
//! - `TPT_JWT_ISSUER` — optional. Required `iss` claim.
//! - `TPT_JWT_AUDIENCE` — optional. Required `aud` value.
//! - `TPT_DATABASE_URL` — `postgres://user:pass@host:port/db`. Connect as a role that does not own
//!   the tables and is not a superuser, or RLS does not apply. Unset means data routes return 503.
//! - `TPT_STORE` — set to `memory` for a development store in process memory (lost on restart).
//!   Takes precedence over `TPT_DATABASE_URL`.
//! - `TPT_S3_ENDPOINT`, `TPT_S3_REGION`, `TPT_S3_ACCESS_KEY`, `TPT_S3_SECRET_KEY` — object store
//!   for neutral models. Endpoint must be plain `http://host[:port]`. Unset means model
//!   ingestion returns 503.
//! - `TPT_S3_EXPORT_BUCKET` — bucket that takeoff exports (CSV/XLSX) are written to. Unset means
//!   exports return 503.
//!
//! Logs are one JSON object per line on stdout. The process holds no state of its own
//! except the development store named above.

use std::collections::BTreeMap;
use std::convert::Infallible;
use std::pin::pin;
use std::sync::Arc;
use std::time::Duration;
use std::time::{SystemTime, UNIX_EPOCH};

use bytes::Bytes;
use http::{header, Request, Response, StatusCode};
use http_body_util::{BodyExt, Full, LengthLimitError, Limited};
use hyper::body::Incoming;
use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper_util::rt::TokioIo;
use hyper_util::server::graceful::GracefulShutdown;
use tokio::net::TcpListener;
use tpt_app_bim_qto_api::blobs::{BlobError, BlobSource};
use tpt_app_bim_qto_api::ingest::MAX_NEUTRAL_MODEL_BYTES;
use tpt_app_bim_qto_api::repo::{InMemoryRepo, Repo, UnavailableRepo};
use tpt_app_bim_qto_api::{Gateway, MAX_JSON_BODY_BYTES};
use tpt_app_bim_qto_auth::Validator;
use tpt_app_bim_qto_persist::object_store::{ObjectStore, ObjectStoreConfig, StoreError};
use tpt_app_bim_qto_persist::postgres::PgRepo;
use tpt_app_bim_qto_persist::sigv4::Credentials;

const DEFAULT_BIND: &str = "127.0.0.1:8080";
const DEFAULT_DB_POOL_SIZE: usize = 8;
const DEFAULT_GRACE_SECS: u64 = 25;
const DEFAULT_S3_REGION: &str = "us-east-1";

#[tokio::main]
async fn main() -> std::process::ExitCode {
    let bind = std::env::var("TPT_BIND_ADDR").unwrap_or_else(|_| DEFAULT_BIND.to_owned());
    let grace = Duration::from_secs(
        std::env::var("TPT_SHUTDOWN_GRACE_SECS")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(DEFAULT_GRACE_SECS),
    );

    let listener = match TcpListener::bind(&bind).await {
        Ok(l) => l,
        Err(e) => {
            log(
                "error",
                "bind failed",
                &[("addr", bind.as_str()), ("err", &e.to_string())],
            );
            return std::process::ExitCode::FAILURE;
        }
    };
    log(
        "info",
        "listening",
        &[
            ("addr", bind.as_str()),
            ("version", env!("CARGO_PKG_VERSION")),
        ],
    );

    let validator = build_validator();
    let blobs = build_blobs();
    if std::env::var("TPT_STORE").as_deref() == Ok("memory") {
        log(
            "warn",
            "TPT_STORE=memory: data is kept in process memory and lost on restart; development only",
            &[],
        );
        run(InMemoryRepo::new(), listener, grace, validator, blobs).await;
    } else if let Ok(url) = std::env::var("TPT_DATABASE_URL") {
        match PgRepo::connect(&url, DEFAULT_DB_POOL_SIZE) {
            Ok(repo) => {
                log("info", "postgres pool configured", &[]);
                run(repo, listener, grace, validator, blobs).await;
            }
            Err(e) => {
                // Secrets are not logged: the URL is never printed, only the reason.
                log(
                    "error",
                    "database configuration rejected",
                    &[("err", &e.to_string())],
                );
                return std::process::ExitCode::FAILURE;
            }
        }
    } else {
        log(
            "warn",
            "no database configured (TPT_DATABASE_URL); data routes will return 503",
            &[],
        );
        run(UnavailableRepo, listener, grace, validator, blobs).await;
    }
    log("info", "stopped", &[]);
    std::process::ExitCode::SUCCESS
}

async fn run<R: Repo + 'static>(
    repo: R,
    listener: TcpListener,
    grace: Duration,
    validator: Option<Validator>,
    blobs: Blobs,
) {
    let gateway = Gateway::new(validator, repo, blobs);
    let gateway = match std::env::var("TPT_S3_EXPORT_BUCKET") {
        Ok(bucket) if !bucket.is_empty() => gateway.with_export_bucket(bucket),
        _ => gateway,
    };
    let gateway = Arc::new(gateway);
    serve(listener, grace, gateway).await;
}

/// Accept connections until a shutdown signal arrives, then drain in-flight
/// connections for at most `grace`.
async fn serve<R, B>(listener: TcpListener, grace: Duration, gateway: Arc<Gateway<R, B>>)
where
    R: Repo + 'static,
    B: BlobSource + 'static,
{
    let graceful = GracefulShutdown::new();
    let mut shutdown = pin!(shutdown_signal());

    loop {
        tokio::select! {
            accepted = listener.accept() => {
                let (stream, _peer) = match accepted {
                    Ok(pair) => pair,
                    Err(e) => {
                        log("warn", "accept failed", &[("err", &e.to_string())]);
                        continue;
                    }
                };
                let conn = http1::Builder::new()
                    .serve_connection(TokioIo::new(stream), {
                        let gateway = gateway.clone();
                        service_fn(move |req| handle(gateway.clone(), req))
                    });
                let watched = graceful.watch(conn);
                tokio::spawn(async move {
                    if let Err(e) = watched.await {
                        log("debug", "connection ended with error", &[("err", &e.to_string())]);
                    }
                });
            }
            () = &mut shutdown => {
                log("info", "shutdown signal received", &[]);
                break;
            }
        }
    }

    tokio::select! {
        () = graceful.shutdown() => log("info", "connections drained", &[]),
        () = tokio::time::sleep(grace) => log("warn", "grace period expired; closing", &[]),
    }
}

async fn handle<R, B>(
    gateway: Arc<Gateway<R, B>>,
    req: Request<Incoming>,
) -> Result<Response<Full<Bytes>>, Infallible>
where
    R: Repo + 'static,
    B: BlobSource + 'static,
{
    let (parts, body) = req.into_parts();
    // The body is capped while it is read, so an oversized request never reaches the gateway.
    let bytes = match Limited::new(body, MAX_JSON_BODY_BYTES).collect().await {
        Ok(collected) => collected.to_bytes(),
        Err(e) => {
            let too_large = e.downcast_ref::<LengthLimitError>().is_some();
            let (status, msg): (StatusCode, &'static [u8]) = if too_large {
                (
                    StatusCode::PAYLOAD_TOO_LARGE,
                    br#"{"error":{"code":"payload_too_large","message":"request body is over the size limit"}}"#,
                )
            } else {
                (
                    StatusCode::BAD_REQUEST,
                    br#"{"error":{"code":"invalid_body","message":"request body could not be read"}}"#,
                )
            };
            return Ok(Response::builder()
                .status(status)
                .header(header::CONTENT_TYPE, "application/json")
                .body(Full::new(Bytes::from_static(msg)))
                .unwrap_or_else(|_| Response::new(Full::new(Bytes::new()))));
        }
    };
    Ok(gateway
        .handle(Request::from_parts(parts, bytes), now_secs())
        .await)
}

/// Object store for neutral models. `Off` when no store is configured.
enum Blobs {
    S3(ObjectStore),
    Off,
}

impl BlobSource for Blobs {
    async fn fetch(&self, bucket: &str, key: &str) -> Result<Bytes, BlobError> {
        match self {
            Blobs::Off => Err(BlobError::NotConfigured),
            Blobs::S3(store) => store
                .get(bucket, key, MAX_NEUTRAL_MODEL_BYTES)
                .await
                .map_err(|e| match e {
                    StoreError::NotFound => BlobError::NotFound,
                    StoreError::TooLarge(_) => BlobError::TooLarge,
                    // Log the cause without the request details; the client gets a generic message.
                    _ => BlobError::Failed("object store request failed".to_owned()),
                }),
        }
    }

    async fn put(&self, bucket: &str, key: &str, body: Bytes) -> Result<(), BlobError> {
        match self {
            Blobs::Off => Err(BlobError::NotConfigured),
            Blobs::S3(store) => store
                .put(bucket, key, body)
                .await
                .map_err(|_| BlobError::Failed("object store request failed".to_owned())),
        }
    }

    fn presign_get(
        &self,
        bucket: &str,
        key: &str,
        expires_secs: u64,
        now: u64,
    ) -> Result<String, BlobError> {
        match self {
            Blobs::Off => Err(BlobError::NotConfigured),
            Blobs::S3(store) => store
                .presigned_get_url(bucket, key, expires_secs, now)
                .map_err(|_| BlobError::Failed("object store request failed".to_owned())),
        }
    }
}

fn build_blobs() -> Blobs {
    let vars = (
        std::env::var("TPT_S3_ENDPOINT"),
        std::env::var("TPT_S3_ACCESS_KEY"),
        std::env::var("TPT_S3_SECRET_KEY"),
    );
    let (Ok(endpoint), Ok(access), Ok(secret)) = vars else {
        log(
            "warn",
            "object store not configured; model ingestion will return 503",
            &[],
        );
        return Blobs::Off;
    };
    let region = std::env::var("TPT_S3_REGION").unwrap_or_else(|_| DEFAULT_S3_REGION.to_owned());
    let config = ObjectStoreConfig {
        endpoint: endpoint.clone(),
        region,
        credentials: Credentials::new(access, secret),
    };
    match ObjectStore::new(config) {
        Ok(store) => {
            log(
                "info",
                "object store configured",
                &[("endpoint", endpoint.as_str())],
            );
            Blobs::S3(store)
        }
        Err(e) => {
            log(
                "warn",
                "object store endpoint rejected; model ingestion will return 503",
                &[("err", &e.to_string())],
            );
            Blobs::Off
        }
    }
}

/// Build the JWT validator from the environment. Without a secret, auth is off and
/// every protected route returns 401 (fail closed).
fn build_validator() -> Option<Validator> {
    let Ok(secret) = std::env::var("TPT_JWT_SECRET") else {
        log(
            "warn",
            "TPT_JWT_SECRET not set; protected routes will return 401",
            &[],
        );
        return None;
    };
    if secret.len() < 32 {
        log(
            "warn",
            "TPT_JWT_SECRET is shorter than 32 bytes; protected routes will return 401",
            &[],
        );
        return None;
    }
    let mut validator = Validator::new(secret.as_bytes());
    if let Ok(issuer) = std::env::var("TPT_JWT_ISSUER") {
        validator = validator.with_issuer(issuer);
    }
    if let Ok(audience) = std::env::var("TPT_JWT_AUDIENCE") {
        validator = validator.with_audience(audience);
    }
    Some(validator)
}

/// Seconds since the Unix epoch. If the clock is before the epoch, returns `u64::MAX`,
/// so every token looks expired and the server fails closed.
fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(u64::MAX)
}

/// Resolves on Ctrl-C everywhere, and additionally on SIGTERM on Unix (Kubernetes sends SIGTERM).
async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };

    #[cfg(unix)]
    {
        use tokio::signal::unix::{signal, SignalKind};
        let terminate = async {
            match signal(SignalKind::terminate()) {
                Ok(mut s) => {
                    s.recv().await;
                }
                Err(_) => std::future::pending::<()>().await,
            }
        };
        tokio::select! {
            () = ctrl_c => {},
            () = terminate => {},
        }
    }

    #[cfg(not(unix))]
    ctrl_c.await;
}

/// Write one JSON log line to stdout.
fn log(level: &str, msg: &str, fields: &[(&str, &str)]) {
    let mut line = BTreeMap::new();
    line.insert("level".to_owned(), level.to_owned());
    line.insert("msg".to_owned(), msg.to_owned());
    line.insert("service".to_owned(), "tpt-app-bim-qto-server".to_owned());
    for (k, v) in fields {
        line.insert((*k).to_owned(), (*v).to_owned());
    }
    match nanojson::stringify(&line) {
        Ok(s) => println!("{s}"),
        Err(_) => println!(r#"{{"level":"error","msg":"log serialization failed"}}"#),
    }
}
