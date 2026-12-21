use axum::body::Body;
use axum::http::{Request, StatusCode};
use daylog_server::health::health_router;
use tower::ServiceExt;

#[tokio::test]
async fn healthz_returns_200_ok() {
    let app = health_router();
    let req = Request::builder()
        .method("GET")
        .uri("/healthz")
        .body(Body::empty())
        .unwrap();

    let resp = app.oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = axum::body::to_bytes(resp.into_body(), usize::MAX)
        .await
        .unwrap();
    let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(json["status"], "ok");
}
