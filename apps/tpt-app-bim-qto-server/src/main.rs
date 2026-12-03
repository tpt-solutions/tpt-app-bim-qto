// SPDX-License-Identifier: MIT OR Apache-2.0
//! tpt-app-bim-qto-server: the unified backend binary.
//!
//! Configuration comes from the environment (ConfigMap in Kubernetes):
//! - `TPT_BIND_ADDR` — listen address, default `127.0.0.1:8080`
//! - `TPT_SHUTDOWN_GRACE_SECS` — drain window after SIGTERM, default `25`
//!
//! Logs are one JSON object per line on stdout. The process holds no local state.

use std::collections::BTreeMap;
use std::convert::Infallible;
use std::pin::pin;
use std::time::Duration;

use bytes::Bytes;
use http::{Request, Response};
use http_body_util::Full;
use hyper::body::Incoming;
use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper_util::rt::TokioIo;
use hyper_util::server::graceful::GracefulShutdown;
use tokio::net::TcpListener;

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

    serve(listener, grace).await;
    log("info", "stopped", &[]);
    std::process::ExitCode::SUCCESS
}

/// Accept connections until a shutdown signal arrives, then drain in-flight
/// connections for at most `grace`.
async fn serve(listener: TcpListener, grace: Duration) {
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
                    .serve_connection(TokioIo::new(stream), service_fn(handle));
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

async fn handle(req: Request<Incoming>) -> Result<Response<Full<Bytes>>, Infallible> {
    Ok(tpt_app_bim_qto_api::route(&req))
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
