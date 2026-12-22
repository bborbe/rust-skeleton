//! The HTTP surface.

use std::any::Any;
use std::sync::Arc;

use axum::extract::{DefaultBodyLimit, FromRef};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router, middleware};
use serde::Serialize;
use tower_http::catch_panic::CatchPanicLayer;

use crate::config::BuildInfo;
use crate::health::{self, Readiness};
use crate::metrics::{self, Metrics};

/// Stated instead of left to the framework default.
const MAX_BODY_BYTES: usize = 1024 * 1024;

/// What the handlers need, passed in rather than read from globals, so that
/// tests can drive it.
#[derive(Clone, Debug, FromRef)]
pub struct AppState {
    pub readiness: Readiness,
    pub build: Arc<BuildInfo>,
    pub metrics: Metrics,
}

#[derive(Serialize)]
struct ErrorBody {
    error: &'static str,
}

fn error(status: StatusCode, error: &'static str) -> Response {
    (status, Json(ErrorBody { error })).into_response()
}

pub fn router(state: AppState) -> Router {
    let routes: Router<AppState> = Router::new()
        .route("/healthz", get(health::healthz))
        .route("/readiness", get(health::readiness))
        .route("/version", get(health::version))
        .route("/metrics", get(metrics::metrics));
    with_middleware(routes, state)
}

/// Error responses, limits and metrics. A layer covers only what was added
/// before it, so routes must be complete when this is called.
fn with_middleware(routes: Router<AppState>, state: AppState) -> Router {
    routes
        .fallback(|| async { error(StatusCode::NOT_FOUND, "not found") })
        .method_not_allowed_fallback(|| async {
            error(StatusCode::METHOD_NOT_ALLOWED, "method not allowed")
        })
        .layer(DefaultBodyLimit::max(MAX_BODY_BYTES))
        .layer(CatchPanicLayer::custom(|_: Box<dyn Any + Send>| {
            error(StatusCode::INTERNAL_SERVER_ERROR, "internal server error")
        }))
        // Outermost, so that panics are counted as 500.
        .layer(middleware::from_fn_with_state(
            state.metrics.clone(),
            metrics::track,
        ))
        .with_state(state)
}

#[cfg(test)]
mod tests {
    use axum::body::Body;
    use axum::http::Request;
    use http_body_util::BodyExt;
    use serde_json::{Value, json};
    use tower::ServiceExt;

    use super::*;

    fn state(ready: bool) -> AppState {
        AppState {
            readiness: Readiness::new(ready),
            build: Arc::new(BuildInfo {
                version: "v1.2.3".into(),
                commit: "abc".into(),
                date: "today".into(),
            }),
            metrics: Metrics::new().unwrap(),
        }
    }

    async fn send(app: &Router, method: &str, path: &str) -> (StatusCode, String) {
        let request = Request::builder()
            .method(method)
            .uri(path)
            .body(Body::empty())
            .unwrap();
        let response = app.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let body = response.into_body().collect().await.unwrap().to_bytes();
        (status, String::from_utf8(body.to_vec()).unwrap())
    }

    async fn get_json(app: &Router, path: &str) -> (StatusCode, Value) {
        let (status, body) = send(app, "GET", path).await;
        (status, serde_json::from_str(&body).unwrap())
    }

    #[tokio::test]
    async fn healthz_reports_ok() {
        let app = router(state(true));
        let expected = (StatusCode::OK, json!({"status": "ok"}));
        assert_eq!(get_json(&app, "/healthz").await, expected);
    }

    #[tokio::test]
    async fn readiness_reports_ready() {
        let app = router(state(true));
        let expected = (StatusCode::OK, json!({"status": "ready"}));
        assert_eq!(get_json(&app, "/readiness").await, expected);
    }

    #[tokio::test]
    async fn readiness_returns_503_so_that_k8s_drains_instead_of_restarting() {
        let app = router(state(false));
        let expected = (
            StatusCode::SERVICE_UNAVAILABLE,
            json!({"status": "not-ready"}),
        );
        assert_eq!(get_json(&app, "/readiness").await, expected);
    }

    #[tokio::test]
    async fn liveness_stays_ok_while_not_ready_so_that_the_pod_is_not_restarted() {
        let app = router(state(false));
        assert_eq!(get_json(&app, "/healthz").await.0, StatusCode::OK);
    }

    #[tokio::test]
    async fn version_exposes_the_build_metadata() {
        let app = router(state(true));
        let build = json!({"version": "v1.2.3", "commit": "abc", "date": "today"});
        assert_eq!(get_json(&app, "/version").await, (StatusCode::OK, build));
    }

    #[tokio::test]
    async fn unknown_paths_and_methods_get_a_json_error() {
        let app = router(state(true));
        let not_found = (StatusCode::NOT_FOUND, json!({"error": "not found"}));
        assert_eq!(get_json(&app, "/nope").await, not_found);
        let (status, body) = send(&app, "POST", "/healthz").await;
        assert_eq!(status, StatusCode::METHOD_NOT_ALLOWED);
        assert_eq!(body, r#"{"error":"method not allowed"}"#);
    }

    #[tokio::test]
    async fn metrics_use_the_route_template_and_bounded_labels() {
        let routes: Router<AppState> = Router::new()
            .route("/metrics", get(metrics::metrics))
            .route("/orders/{id}", get(|| async { "order" }));
        let app = with_middleware(routes, state(true));
        send(&app, "GET", "/orders/1").await;
        send(&app, "GET", "/orders/2").await;
        send(&app, "GET", "/scan/a").await;
        send(&app, "GET", "/scan/b").await;
        send(&app, "INVENTED", "/scan/c").await;

        let (status, body) = send(&app, "GET", "/metrics").await;
        assert_eq!(status, StatusCode::OK);
        for line in [
            r#"http_requests_total{method="GET",route="/orders/{id}",status="200"} 2"#,
            r#"http_requests_total{method="GET",route="unmatched",status="404"} 2"#,
            r#"http_requests_total{method="other",route="unmatched",status="404"} 1"#,
            r#"http_request_duration_seconds_count{method="GET",route="/orders/{id}"} 2"#,
        ] {
            assert!(body.contains(line), "{line} is missing in:\n{body}");
        }
        assert!(!body.contains("/scan"), "raw path in:\n{body}");
    }

    #[tokio::test]
    async fn a_panic_becomes_a_counted_500() {
        async fn broken() -> StatusCode {
            panic!("broken handler")
        }
        let routes: Router<AppState> = Router::new()
            .route("/metrics", get(metrics::metrics))
            .route("/broken", get(broken));
        let app = with_middleware(routes, state(true));
        let expected = (
            StatusCode::INTERNAL_SERVER_ERROR,
            json!({"error": "internal server error"}),
        );
        assert_eq!(get_json(&app, "/broken").await, expected);
        let (_, body) = send(&app, "GET", "/metrics").await;
        assert!(body.contains(r#"route="/broken",status="500"} 1"#));
    }
}
