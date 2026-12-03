// SPDX-License-Identifier: MIT OR Apache-2.0
//! tpt-app-bim-qto-server: the unified backend binary.
//!
//! Configuration comes from the environment (ConfigMap in Kubernetes):
//! - `TPT_BIND_ADDR` — listen address, default `127.0.0.1:8080`
//! - `TPT_SHUTDOWN_GRACE_SECS` — drain window after SIGTERM, default `25`
//! - `TPT_JWT_SECRET` — HS256 shared secret. Unset means every protected route returns 401.
//! - `TPT_JWT_ISSUER` — optional. Required `iss` claim.
//! - `TPT_JWT_AUDIENCE` — optional. Required `aud` value.
//!
//! Logs are one JSON object per line on stdout. The process holds no local state.

use std::collections::BTreeMap;
use std::convert::Infallible;
use std::pin::pin;
use std::sync::Arc;
use std::time::Duration;
use std::time::{SystemTime, UNIX_EPOCH};

use bytes::Bytes;
use http::{Request, Response};
use http_body_util::Full;
use hyper::body::Incoming;
use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper_util::rt::TokioIo;
use hyper_util::server::graceful::GracefulShutdown;
use tokio::net::TcpListener;
use tpt_app_bim_qto_api::Gateway;
use tpt_app_bim_qto_auth::Validator;

const DEFAULT_BIND: &str = "127.0.0.1:8080";
const DEFAULT_GRACE_SECS: u64 = 25;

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

    let gateway = Arc::new(build_gateway());
    serve(listener, grace, gateway).await;
    log("info", "stopped", &[]);
    std::process::ExitCode::SUCCESS
}

/// Accept connections until a shutdown signal arrives, then drain in-flight
/// connections for at most `grace`.
async fn serve(listener: TcpListener, grace: Duration, gateway: Arc<Gateway>) {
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

async fn handle(
    gateway: Arc<Gateway>,
    req: Request<Incoming>,
) -> Result<Response<Full<Bytes>>, Infallible> {
    Ok(gateway.handle(&req, now_secs()))
}

/// Build the gateway from the JWT environment. Without a secret, auth is off and
/// every protected route returns 401 (fail closed).
fn build_gateway() -> Gateway {
    let Ok(secret) = std::env::var("TPT_JWT_SECRET") else {
        log(
            "warn",
            "TPT_JWT_SECRET not set; protected routes will return 401",
            &[],
        );
        return Gateway::new(None);
    };
    if secret.len() < 32 {
        log(
            "warn",
            "TPT_JWT_SECRET is shorter than 32 bytes; protected routes will return 401",
            &[],
        );
        return Gateway::new(None);
    }
    let mut validator = Validator::new(secret.as_bytes());
    if let Ok(issuer) = std::env::var("TPT_JWT_ISSUER") {
        validator = validator.with_issuer(issuer);
    }
    if let Ok(audience) = std::env::var("TPT_JWT_AUDIENCE") {
        validator = validator.with_audience(audience);
    }
    Gateway::new(Some(validator))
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
