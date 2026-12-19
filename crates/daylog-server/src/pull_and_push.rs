use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use axum::{
    extract::State,
    http::{HeaderMap, StatusCode},
    routing::{get, post},
    Json, Router,
};
use daylog_integrations::pull_connector::{ChannelPreferences, FailedPullJob};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Browser Web Push subscription payload.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PushSubscription {
    pub endpoint: String,
    pub p256dh: String,
    pub auth: String,
}

/// Shared state for Phase 2 notification channel preferences, Web Push subscriptions,
/// and scheduled pull connector failed-job visibility.
#[derive(Clone, Default)]
pub struct PullAndPushState {
    channel_prefs: Arc<Mutex<HashMap<Uuid, ChannelPreferences>>>,
    push_subscriptions: Arc<Mutex<HashMap<Uuid, Vec<PushSubscription>>>>,
    failed_pull_jobs: Arc<Mutex<Vec<FailedPullJob>>>,
}

impl PullAndPushState {
    pub fn record_failed_jobs(&self, jobs: Vec<FailedPullJob>) {
        if let Ok(mut queue) = self.failed_pull_jobs.lock() {
            queue.extend(jobs);
        }
    }
}

fn extract_actor_id(headers: &HeaderMap) -> Result<Uuid, StatusCode> {
    headers
        .get("x-user-id")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| Uuid::parse_str(s).ok())
        .ok_or(StatusCode::UNAUTHORIZED)
}

async fn get_channel_preferences(
    State(state): State<PullAndPushState>,
    headers: HeaderMap,
) -> Result<Json<ChannelPreferences>, StatusCode> {
    let user_id = extract_actor_id(&headers)?;
    let prefs = state
        .channel_prefs
        .lock()
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        .get(&user_id)
        .cloned()
        .unwrap_or_default();
    Ok(Json(prefs))
}

async fn update_channel_preferences(
    State(state): State<PullAndPushState>,
    headers: HeaderMap,
    Json(prefs): Json<ChannelPreferences>,
) -> Result<Json<ChannelPreferences>, StatusCode> {
    let user_id = extract_actor_id(&headers)?;
    state
        .channel_prefs
        .lock()
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        .insert(user_id, prefs.clone());
    Ok(Json(prefs))
}

async fn register_push_subscription(
    State(state): State<PullAndPushState>,
    headers: HeaderMap,
    Json(sub): Json<PushSubscription>,
) -> Result<StatusCode, StatusCode> {
    let user_id = extract_actor_id(&headers)?;
    if sub.endpoint.trim().is_empty() {
        return Err(StatusCode::BAD_REQUEST);
    }
    let mut map = state
        .push_subscriptions
        .lock()
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let subs = map.entry(user_id).or_default();
    if !subs.iter().any(|s| s.endpoint == sub.endpoint) {
        subs.push(sub);
    }
    Ok(StatusCode::CREATED)
}

async fn list_failed_pull_jobs(
    State(state): State<PullAndPushState>,
    headers: HeaderMap,
) -> Result<Json<Vec<FailedPullJob>>, StatusCode> {
    let _user_id = extract_actor_id(&headers)?;
    let jobs = state
        .failed_pull_jobs
        .lock()
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        .clone();
    Ok(Json(jobs))
}

/// Router exposing Phase 2 channel preferences, Web Push subscription registration,
/// and failed pull-connector queue inspection without altering MVP routes.
pub fn pull_and_push_router(state: PullAndPushState) -> Router {
    Router::new()
        .route(
            "/api/v1/notifications/channels",
            get(get_channel_preferences).put(update_channel_preferences),
        )
        .route(
            "/api/v1/notifications/push-subscriptions",
            post(register_push_subscription),
        )
        .route(
            "/api/v1/integrations/pull/failed-queue",
            get(list_failed_pull_jobs),
        )
        .with_state(state)
}
