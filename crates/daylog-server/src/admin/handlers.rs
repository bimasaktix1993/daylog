use super::*;

async fn get_settings_h(
    State(s): State<AdminService>,
    headers: HeaderMap,
) -> Result<Json<InstallationSettingsDto>, AdminError> {
    Ok(Json(s.get_settings(extract_actor_id(&headers)?).await?))
}

async fn update_settings_h(
    State(s): State<AdminService>,
    headers: HeaderMap,
    Json(req): Json<InstallationSettingsDto>,
) -> Result<Json<InstallationSettingsDto>, AdminError> {
    Ok(Json(
        s.update_settings(extract_actor_id(&headers)?, req).await?,
    ))
}

async fn upsert_calendar_h(
    State(s): State<AdminService>,
    headers: HeaderMap,
    Json(req): Json<UpdateCalendarDayRequest>,
) -> Result<Json<Value>, AdminError> {
    let id = s
        .upsert_calendar_day(extract_actor_id(&headers)?, req)
        .await?;
    Ok(Json(json!({ "id": id })))
}

async fn assign_role_h(
    State(s): State<AdminService>,
    headers: HeaderMap,
    Json(req): Json<AssignUserRoleRequest>,
) -> Result<Json<Value>, AdminError> {
    let id = s.assign_user_role(extract_actor_id(&headers)?, req).await?;
    Ok(Json(json!({ "id": id })))
}

async fn list_integrations_h(
    State(s): State<AdminService>,
    headers: HeaderMap,
) -> Result<Json<Vec<IntegrationSourceSummary>>, AdminError> {
    Ok(Json(
        s.list_integrations(extract_actor_id(&headers)?).await?,
    ))
}

async fn toggle_integration_h(
    State(s): State<AdminService>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Json(req): Json<ToggleIntegrationRequest>,
) -> Result<StatusCode, AdminError> {
    s.toggle_integration(extract_actor_id(&headers)?, id, req.is_active)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn diary_version_logs_h(
    State(s): State<AdminService>,
    headers: HeaderMap,
    Query(q): Query<LogFilterQuery>,
) -> Result<Json<Vec<DiaryVersionLogDto>>, AdminError> {
    Ok(Json(
        s.list_diary_version_logs(extract_actor_id(&headers)?, q.limit)
            .await?,
    ))
}

async fn user_activity_logs_h(
    State(s): State<AdminService>,
    headers: HeaderMap,
    Query(q): Query<LogFilterQuery>,
) -> Result<Json<Vec<AuditLogEntryDto>>, AdminError> {
    Ok(Json(
        s.list_user_activity_logs(extract_actor_id(&headers)?, q.limit)
            .await?,
    ))
}

async fn security_logs_h(
    State(s): State<AdminService>,
    headers: HeaderMap,
    Query(q): Query<LogFilterQuery>,
) -> Result<Json<Vec<AuditLogEntryDto>>, AdminError> {
    Ok(Json(
        s.list_security_logs(extract_actor_id(&headers)?, q.limit)
            .await?,
    ))
}

async fn integration_logs_h(
    State(s): State<AdminService>,
    headers: HeaderMap,
    Query(q): Query<LogFilterQuery>,
) -> Result<Json<Vec<IntegrationEventLogDto>>, AdminError> {
    Ok(Json(
        s.list_integration_logs(extract_actor_id(&headers)?, q.limit)
            .await?,
    ))
}

async fn mcp_logs_h(
    State(s): State<AdminService>,
    headers: HeaderMap,
    Query(q): Query<LogFilterQuery>,
) -> Result<Json<Vec<AuditLogEntryDto>>, AdminError> {
    Ok(Json(
        s.list_mcp_logs(extract_actor_id(&headers)?, q.limit)
            .await?,
    ))
}

async fn ai_usage_logs_h(
    State(s): State<AdminService>,
    headers: HeaderMap,
    Query(q): Query<LogFilterQuery>,
) -> Result<Json<Vec<AiUsageLogDto>>, AdminError> {
    Ok(Json(
        s.list_ai_usage_logs(extract_actor_id(&headers)?, q.limit)
            .await?,
    ))
}

async fn diary_content_h(
    State(s): State<AdminService>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<Json<Value>, AdminError> {
    let html = s
        .read_diary_content_for_admin(extract_actor_id(&headers)?, id)
        .await?;
    Ok(Json(json!({ "content_html": html })))
}

pub fn admin_router(service: AdminService) -> Router {
    Router::new()
        .route(
            "/api/v1/admin/settings",
            get(get_settings_h).put(update_settings_h),
        )
        .route("/api/v1/admin/calendar", put(upsert_calendar_h))
        .route("/api/v1/admin/roles", post(assign_role_h))
        .route("/api/v1/admin/integrations", get(list_integrations_h))
        .route(
            "/api/v1/admin/integrations/:id/toggle",
            post(toggle_integration_h),
        )
        .route(
            "/api/v1/admin/logs/diary-versions",
            get(diary_version_logs_h),
        )
        .route(
            "/api/v1/admin/logs/user-activity",
            get(user_activity_logs_h),
        )
        .route("/api/v1/admin/logs/security", get(security_logs_h))
        .route("/api/v1/admin/logs/integrations", get(integration_logs_h))
        .route("/api/v1/admin/logs/mcp", get(mcp_logs_h))
        .route("/api/v1/admin/logs/ai-usage", get(ai_usage_logs_h))
        .route("/api/v1/admin/diaries/:id/content", get(diary_content_h))
        .with_state(service)
}
