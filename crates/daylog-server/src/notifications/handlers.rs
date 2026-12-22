use super::*;

async fn list_notifications_handler(
    State(service): State<NotificationService>,
    headers: HeaderMap,
    Query(query): Query<ListNotificationsQuery>,
) -> Result<Json<Vec<NotificationRecord>>, NotificationError> {
    let user_id = extract_actor_id(&headers)?;
    Ok(Json(
        service
            .list_notifications(user_id, query.unread_only)
            .await?,
    ))
}

async fn mark_read_handler(
    State(service): State<NotificationService>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, NotificationError> {
    let user_id = extract_actor_id(&headers)?;
    service.mark_as_read(user_id, id).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn update_preferences_handler(
    State(service): State<NotificationService>,
    headers: HeaderMap,
    Json(prefs): Json<NotificationPreferences>,
) -> Result<Json<NotificationPreferences>, NotificationError> {
    let user_id = extract_actor_id(&headers)?;
    Ok(Json(service.upsert_preferences(user_id, &prefs).await?))
}

pub fn notifications_router(service: NotificationService) -> Router {
    Router::new()
        .route("/api/v1/notifications", get(list_notifications_handler))
        .route("/api/v1/notifications/:id/read", post(mark_read_handler))
        .route(
            "/api/v1/notifications/preferences",
            put(update_preferences_handler),
        )
        .with_state(service)
}
