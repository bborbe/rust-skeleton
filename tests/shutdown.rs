//! The shutdown sequence, against a real listener on an ephemeral port.

#![allow(clippy::expect_used, reason = "helpers outside #[test] functions")]

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::{Duration, Instant};

use axum::Router;
use axum::routing::get;
use rust_skeleton::config::{BuildInfo, ShutdownConfig};
use rust_skeleton::health::Readiness;
use rust_skeleton::metrics::Metrics;
use rust_skeleton::router::{AppState, router};
use rust_skeleton::server::{ServerError, serve};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::oneshot;
use tokio::task::JoinHandle;
use tokio::time;

struct Running {
    address: SocketAddr,
    readiness: Readiness,
    stop: oneshot::Sender<()>,
    server: JoinHandle<Result<(), ServerError>>,
}

async fn start(delay: u64, timeout: u64) -> Running {
    let readiness = Readiness::new(true);
    let app = router(AppState {
        readiness: readiness.clone(),
        build: Arc::new(BuildInfo {
            version: String::new(),
            commit: String::new(),
            date: String::new(),
        }),
        metrics: Metrics::new().expect("metrics"),
    })
    .merge(Router::new().route(
        "/slow",
        get(|| async {
            time::sleep(Duration::from_millis(400)).await;
            "done"
        }),
    ));
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let address = listener.local_addr().expect("address");
    let (stop, stopped) = oneshot::channel();
    let shutdown = ShutdownConfig {
        delay: Duration::from_millis(delay),
        timeout: Duration::from_millis(timeout),
    };
    let server = tokio::spawn({
        let readiness = readiness.clone();
        async move {
            let signal = async {
                let _ = stopped.await;
                "test"
            };
            serve(listener, app, &readiness, shutdown, signal).await
        }
    });
    Running {
        address,
        readiness,
        stop,
        server,
    }
}

async fn request(address: SocketAddr, path: &str) -> String {
    let mut stream = TcpStream::connect(address).await.expect("connect");
    let request = format!("GET {path} HTTP/1.1\r\nHost: test\r\nConnection: close\r\n\r\n");
    stream.write_all(request.as_bytes()).await.expect("write");
    let mut response = String::new();
    stream.read_to_string(&mut response).await.expect("read");
    response
}

async fn wait_until_not_ready(readiness: &Readiness) {
    while readiness.is_ready() {
        time::sleep(Duration::from_millis(5)).await;
    }
}

#[tokio::test]
async fn a_new_connection_sees_the_503_before_the_listener_closes() {
    let running = start(500, 5000).await;
    assert!(
        request(running.address, "/readiness")
            .await
            .starts_with("HTTP/1.1 200")
    );

    running.stop.send(()).unwrap();
    wait_until_not_ready(&running.readiness).await;
    assert!(
        request(running.address, "/readiness")
            .await
            .starts_with("HTTP/1.1 503")
    );

    running.server.await.unwrap().unwrap();
    assert!(TcpStream::connect(running.address).await.is_err());
}

#[tokio::test]
async fn in_flight_requests_finish() {
    let running = start(0, 5000).await;
    let slow = tokio::spawn(request(running.address, "/slow"));
    time::sleep(Duration::from_millis(100)).await;
    running.stop.send(()).unwrap();
    assert!(slow.await.unwrap().ends_with("done"));
    running.server.await.unwrap().unwrap();
}

#[tokio::test]
async fn an_idle_connection_does_not_hold_up_the_shutdown() {
    let running = start(0, 5000).await;
    let _idle = TcpStream::connect(running.address).await.unwrap();
    time::sleep(Duration::from_millis(100)).await;
    let start = Instant::now();
    running.stop.send(()).unwrap();
    running.server.await.unwrap().unwrap();
    assert!(start.elapsed() < Duration::from_secs(2));
}

#[tokio::test]
async fn the_timeout_ends_a_drain_that_takes_too_long() {
    let running = start(0, 50).await;
    let _slow = tokio::spawn(request(running.address, "/slow"));
    time::sleep(Duration::from_millis(100)).await;
    running.stop.send(()).unwrap();
    let result = running.server.await.unwrap();
    assert!(matches!(result, Err(ServerError::DrainTimeout(_))));
}
