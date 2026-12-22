//! Liveness and readiness are different questions, and conflating them causes
//! outages:
//!
//! - `/healthz`: "is this process alive?" A failure makes Kubernetes restart
//!   the pod, so it must not depend on anything external. If it checked a
//!   database, a database blip would restart every pod.
//! - `/readiness`: "should this pod receive traffic right now?" A failure only
//!   removes the pod from the Service endpoints. Dependency checks belong here.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use serde::Serialize;

use crate::config::BuildInfo;

/// Whether the pod should get traffic. Clones share the same state.
#[derive(Clone, Debug)]
pub struct Readiness(Arc<AtomicBool>);

impl Readiness {
    pub fn new(ready: bool) -> Self {
        Self(Arc::new(AtomicBool::new(ready)))
    }

    pub fn set(&self, ready: bool) {
        self.0.store(ready, Ordering::Release);
    }

    pub fn is_ready(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }
}

#[derive(Serialize)]
pub struct Status {
    status: &'static str,
}

pub async fn healthz() -> Json<Status> {
    Json(Status { status: "ok" })
}

pub async fn readiness(State(readiness): State<Readiness>) -> (StatusCode, Json<Status>) {
    if readiness.is_ready() {
        (StatusCode::OK, Json(Status { status: "ready" }))
    } else {
        // 503, not 500: it makes Kubernetes drain the pod instead of
        // reporting an application fault.
        let status = Json(Status {
            status: "not-ready",
        });
        (StatusCode::SERVICE_UNAVAILABLE, status)
    }
}

pub async fn version(State(build): State<Arc<BuildInfo>>) -> Response {
    Json(build.as_ref()).into_response()
}
