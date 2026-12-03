// SPDX-License-Identifier: MIT OR Apache-2.0
//! Loopback test: the object store client talks to a small hyper server that
//! keeps objects in memory. The server recomputes each SigV4 signature from the
//! request it received and rejects any mismatch.

use std::{
    collections::HashMap,
    convert::Infallible,
    net::SocketAddr,
    sync::{Arc, Mutex},
};

use bytes::Bytes;
use http_body_util::{BodyExt, Full};
use hyper::{
    body::Incoming, server::conn::http1, service::service_fn, Method, Request, Response, StatusCode,
};
use hyper_util::rt::TokioIo;
use tokio::net::TcpListener;
use tpt_app_bim_qto_persist::{
    object_store::{ObjectStore, ObjectStoreConfig, StoreError},
    sigv4::{sha256_hex, sign, Credentials, SignRequest},
};

type Objects = Arc<Mutex<HashMap<String, Bytes>>>;

const KEY: &str = "AKIAIOSFODNN7EXAMPLE";
const SECRET: &str = "wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLEKEY";

async fn start_fake_store() -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let objects: Objects = Arc::new(Mutex::new(HashMap::new()));
    tokio::spawn(async move {
        loop {
            let (stream, _) = listener.accept().await.unwrap();
            let objects = objects.clone();
            tokio::spawn(async move {
                let service = service_fn(move |req: Request<Incoming>| {
                    let objects = objects.clone();
                    async move { Ok::<_, Infallible>(handle(req, objects).await) }
                });
                let _ = http1::Builder::new()
                    .serve_connection(TokioIo::new(stream), service)
                    .await;
            });
        }
    });
    addr
}

async fn handle(req: Request<Incoming>, objects: Objects) -> Response<Full<Bytes>> {
    // Every request must be signed with the expected key, and the declared
    // payload hash must match the body that actually arrived.
    let auth = req
        .headers()
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_string();
    let declared_hash = req
        .headers()
        .get("x-amz-content-sha256")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_string();
    let req_host = req
        .headers()
        .get("host")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_string();
    let req_amz_date = req
        .headers()
        .get("x-amz-date")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_string();
    let method = req.method().clone();
    let path = req.uri().path().to_string();
    let body = req.into_body().collect().await.unwrap().to_bytes();

    // Recompute the signature from the request as received and compare it.
    // A forged, stale or mis-scoped Authorization header fails here.
    let host = req_host.clone();
    let amz_date = req_amz_date.clone();
    let expected = sign(
        &Credentials::new(KEY, SECRET),
        &SignRequest {
            method: method.as_str(),
            host: &host,
            path: &path,
            query: &[],
            headers: &[],
            payload_sha256: &declared_hash,
            amz_date: &amz_date,
            region: "us-east-1",
            service: "s3",
        },
    )
    .map(|s| s.authorization);
    if expected.as_deref() != Ok(auth.as_str()) || declared_hash != sha256_hex(&body) {
        return reply(StatusCode::FORBIDDEN, Bytes::from_static(b"bad signature"));
    }

    let mut map = objects.lock().unwrap();
    match method {
        Method::PUT => {
            map.insert(path, body);
            reply(StatusCode::OK, Bytes::new())
        }
        Method::GET => match map.get(&path) {
            Some(b) => reply(StatusCode::OK, b.clone()),
            None => reply(StatusCode::NOT_FOUND, Bytes::new()),
        },
        Method::DELETE => match map.remove(&path) {
            Some(_) => reply(StatusCode::NO_CONTENT, Bytes::new()),
            None => reply(StatusCode::NOT_FOUND, Bytes::new()),
        },
        _ => reply(StatusCode::METHOD_NOT_ALLOWED, Bytes::new()),
    }
}

fn reply(status: StatusCode, body: Bytes) -> Response<Full<Bytes>> {
    Response::builder()
        .status(status)
        .body(Full::new(body))
        .unwrap()
}

fn client(addr: SocketAddr) -> ObjectStore {
    ObjectStore::new(ObjectStoreConfig {
        endpoint: format!("http://{addr}"),
        region: "us-east-1".into(),
        credentials: Credentials::new(KEY, SECRET),
    })
    .unwrap()
}

#[tokio::test]
async fn put_get_delete_round_trip() {
    let store = client(start_fake_store().await);
    let body = Bytes::from_static(b"IFC-STEP-DATA");

    store
        .put("models", "project-1/model a.ifc", body.clone())
        .await
        .unwrap();
    assert_eq!(
        store
            .get("models", "project-1/model a.ifc", 1024)
            .await
            .unwrap(),
        body
    );

    store
        .delete("models", "project-1/model a.ifc")
        .await
        .unwrap();
    assert!(matches!(
        store.get("models", "project-1/model a.ifc", 1024).await,
        Err(StoreError::NotFound)
    ));
}

#[tokio::test]
async fn delete_missing_object_is_not_found() {
    let store = client(start_fake_store().await);
    assert!(matches!(
        store.delete("models", "nope").await,
        Err(StoreError::NotFound)
    ));
}

#[tokio::test]
async fn overwrite_replaces_content() {
    let store = client(start_fake_store().await);
    store
        .put("b", "k", Bytes::from_static(b"one"))
        .await
        .unwrap();
    store
        .put("b", "k", Bytes::from_static(b"two"))
        .await
        .unwrap();
    assert_eq!(
        store.get("b", "k", 1024).await.unwrap(),
        Bytes::from_static(b"two")
    );
}

#[tokio::test]
async fn unreachable_endpoint_is_io_error() {
    // Port 1 on loopback is not listening.
    let store = client("127.0.0.1:1".parse().unwrap());
    assert!(matches!(
        store.get("b", "k", 1024).await,
        Err(StoreError::Io(_))
    ));
}

#[tokio::test]
async fn object_over_the_limit_is_rejected() {
    let store = client(start_fake_store().await);
    store
        .put("b", "big", Bytes::from(vec![7u8; 2048]))
        .await
        .unwrap();
    // Content-Length (2048) is above the 1024-byte limit, so nothing is read.
    assert!(matches!(
        store.get("b", "big", 1024).await,
        Err(StoreError::TooLarge(1024))
    ));
    // The same object is returned when the limit allows it.
    assert_eq!(store.get("b", "big", 2048).await.unwrap().len(), 2048);
}

/// Serves two connections, each answering with 8 KiB of chunked data and no Content-Length.
/// This exercises the streaming check, which the Content-Length check cannot catch.
async fn start_chunked_store() -> SocketAddr {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        for _ in 0..2 {
            let (mut sock, _) = listener.accept().await.unwrap();
            let mut buf = [0u8; 4096];
            let _ = sock.read(&mut buf).await;
            let mut resp =
                b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n"
                    .to_vec();
            for _ in 0..8 {
                resp.extend_from_slice(b"400\r\n");
                resp.extend(std::iter::repeat_n(b'x', 1024));
                resp.extend_from_slice(b"\r\n");
            }
            resp.extend_from_slice(b"0\r\n\r\n");
            sock.write_all(&resp).await.unwrap();
            let _ = sock.shutdown().await;
        }
    });
    addr
}

#[tokio::test]
async fn chunked_object_is_capped_while_streaming() {
    let store = client(start_chunked_store().await);
    // The body is 8 KiB with no Content-Length, so only the streaming count can stop it.
    assert!(matches!(
        store.get("b", "k", 2048).await,
        Err(StoreError::TooLarge(2048))
    ));
    assert_eq!(store.get("b", "k", 16384).await.unwrap().len(), 8192);
}

#[tokio::test]
async fn wrong_secret_is_rejected_by_signature_check() {
    // Same key id, wrong secret: the server recomputes the signature and refuses it.
    let addr = start_fake_store().await;
    let store = ObjectStore::new(ObjectStoreConfig {
        endpoint: format!("http://{addr}"),
        region: "us-east-1".into(),
        credentials: Credentials::new(KEY, "not-the-secret"),
    })
    .unwrap();
    assert!(matches!(
        store.put("b", "k", Bytes::from_static(b"x")).await,
        Err(StoreError::Status(StatusCode::FORBIDDEN))
    ));
}
