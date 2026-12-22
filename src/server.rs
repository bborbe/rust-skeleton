//! Listening, signals and the graceful shutdown.

use std::future::{Future, IntoFuture};
use std::io;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use thiserror::Error;
use tokio::net::TcpListener;
use tokio::signal::unix::{Signal, SignalKind, signal};
use tokio::sync::oneshot;
use tokio::task::JoinError;
use tokio::time;

use crate::config::{Config, ShutdownConfig};
use crate::health::Readiness;
use crate::metrics::Metrics;
use crate::router::{AppState, router};

#[derive(Debug, Error)]
pub enum ServerError {
    #[error("cannot register signal handlers: {0}")]
    Signals(#[source] io::Error),
    #[error("cannot create metrics: {0}")]
    Metrics(#[from] prometheus::Error),
    #[error("cannot listen on {address}: {source}")]
    Listen {
        address: SocketAddr,
        source: io::Error,
    },
    #[error("server failed: {0}")]
    Serve(#[source] io::Error),
    #[error("server task failed: {0}")]
    Task(#[from] JoinError),
    #[error("server stopped without a signal")]
    Stopped,
    #[error("requests still running after {0:?}, forcing exit")]
    DrainTimeout(Duration),
}

/// Runs the service until a signal has shut it down.
pub async fn run(config: Config) -> Result<(), ServerError> {
    // Before listening, so that an early signal is not lost.
    let signals = ShutdownSignals::register().map_err(ServerError::Signals)?;

    let readiness = Readiness::new(true);
    let app = router(AppState {
        readiness: readiness.clone(),
        build: Arc::new(config.build.clone()),
        metrics: Metrics::new()?,
    });

    let address = config.address;
    let listener = TcpListener::bind(address)
        .await
        .map_err(|source| ServerError::Listen { address, source })?;
    tracing::info!(
        %address,
        version = config.build.version,
        commit = config.build.commit,
        "listening"
    );

    serve(listener, app, &readiness, config.shutdown, signals.recv()).await
}

/// Serves until `signal` resolves, then shuts down in this order:
///
/// 1. `/readiness` returns 503 while new connections are still accepted for
///    `shutdown.delay`. Kubernetes sends SIGTERM and removes the pod from the
///    Service endpoints concurrently: a listener closed right away refuses the
///    connections still routed here, and no probe could see the 503.
/// 2. The listener closes and in-flight requests drain.
/// 3. After `shutdown.timeout` the drain is given up with an error.
pub async fn serve(
    listener: TcpListener,
    app: Router,
    readiness: &Readiness,
    shutdown: ShutdownConfig,
    signal: impl Future<Output = &'static str>,
) -> Result<(), ServerError> {
    let (close, closed) = oneshot::channel::<()>();
    let server = axum::serve(listener, app).with_graceful_shutdown(async move {
        // An error means that `close` was dropped: nobody waits any more.
        let _ = closed.await;
    });
    let mut server = tokio::spawn(server.into_future());

    let signal = tokio::select! {
        signal = signal => signal,
        result = &mut server => {
            result?.map_err(ServerError::Serve)?;
            return Err(ServerError::Stopped);
        }
    };

    readiness.set(false);
    tracing::info!(signal, delay = ?shutdown.delay, "shutting down, no longer ready");
    time::sleep(shutdown.delay).await;

    tracing::info!(timeout = ?shutdown.timeout, "closing the listener, draining requests");
    drop(close);
    match time::timeout(shutdown.timeout, server).await {
        Ok(result) => result?.map_err(ServerError::Serve),
        Err(_) => Err(ServerError::DrainTimeout(shutdown.timeout)),
    }
}

struct ShutdownSignals {
    terminate: Signal,
    interrupt: Signal,
}

impl ShutdownSignals {
    fn register() -> io::Result<Self> {
        Ok(Self {
            terminate: signal(SignalKind::terminate())?,
            interrupt: signal(SignalKind::interrupt())?,
        })
    }

    /// SIGINT takes the same path, so that Ctrl-C exercises the real shutdown.
    async fn recv(mut self) -> &'static str {
        tokio::select! {
            _ = self.terminate.recv() => "SIGTERM",
            _ = self.interrupt.recv() => "SIGINT",
        }
    }
}
