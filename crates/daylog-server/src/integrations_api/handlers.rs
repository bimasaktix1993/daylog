use super::*;

#[utoipa::path(
    post,
    path = "/api/v1/integrations/activities",
    request_body = BatchActivitiesRequest,
    responses(
        (status = 202, description = "Activities accepted for ingestion", body = BatchActivitiesResponse),
        (status = 401, description = "Unauthorized", body = ApiErrorBody),
        (status = 422, description = "Schema validation failed", body = ApiErrorBody)
    )
)]
async fn api_ingest_activities(
    State(pool): State<PgPool>,
    headers: HeaderMap,
    Json(payload): Json<BatchActivitiesRequest>,
) -> Result<(StatusCode, Json<BatchActivitiesResponse>), IntegrationApiError> {
    let raw_key = extract_api_key(&headers).ok_or(IntegrationApiError::Unauthorized)?;
    let idem_key = headers.get("idempotency-key").and_then(|v| v.to_str().ok());
    let svc = IntegrationApiService::new(&pool);
    let source = svc.authenticate_api_key(raw_key).await?;
    let res = svc.ingest_batch(source.id, idem_key, payload).await?;
    Ok((StatusCode::ACCEPTED, Json(res)))
}

#[utoipa::path(
    patch,
    path = "/api/v1/integrations/activities/{external_id}",
    params(("external_id" = String, Path, description = "External activity identifier")),
    request_body = PatchActivityRequest,
    responses(
        (status = 200, description = "Activity updated"),
        (status = 401, description = "Unauthorized", body = ApiErrorBody),
        (status = 404, description = "Not found", body = ApiErrorBody)
    )
)]
async fn api_patch_activity(
    State(pool): State<PgPool>,
    headers: HeaderMap,
    Path(external_id): Path<String>,
    Json(payload): Json<PatchActivityRequest>,
) -> Result<Json<ActivityItem>, IntegrationApiError> {
    let raw_key = extract_api_key(&headers).ok_or(IntegrationApiError::Unauthorized)?;
    let svc = IntegrationApiService::new(&pool);
    let source = svc.authenticate_api_key(raw_key).await?;
    let updated = svc.patch_activity(source.id, &external_id, payload).await?;
    Ok(Json(updated))
}

#[utoipa::path(
    delete,
    path = "/api/v1/integrations/activities/{external_id}",
    params(("external_id" = String, Path, description = "External activity identifier")),
    request_body = DeleteActivityRequest,
    responses(
        (status = 200, description = "Activity soft-deleted"),
        (status = 401, description = "Unauthorized", body = ApiErrorBody),
        (status = 404, description = "Not found", body = ApiErrorBody)
    )
)]
async fn api_delete_activity(
    State(pool): State<PgPool>,
    headers: HeaderMap,
    Path(external_id): Path<String>,
    Json(payload): Json<DeleteActivityRequest>,
) -> Result<Json<ActivityItem>, IntegrationApiError> {
    let raw_key = extract_api_key(&headers).ok_or(IntegrationApiError::Unauthorized)?;
    let svc = IntegrationApiService::new(&pool);
    let source = svc.authenticate_api_key(raw_key).await?;
    let deleted = svc
        .soft_delete_activity(source.id, &external_id, &payload.source_updated_at)
        .await?;
    Ok(Json(deleted))
}

#[utoipa::path(
    post,
    path = "/api/v1/integrations/webhooks/{source_slug}",
    params(("source_slug" = String, Path, description = "Registered integration source slug")),
    request_body = BatchActivitiesRequest,
    responses(
        (status = 202, description = "Webhook accepted", body = BatchActivitiesResponse),
        (status = 401, description = "Invalid webhook signature", body = ApiErrorBody),
        (status = 404, description = "Source not found", body = ApiErrorBody)
    )
)]
async fn api_receive_webhook(
    State(pool): State<PgPool>,
    headers: HeaderMap,
    Path(source_slug): Path<String>,
    body: Bytes,
) -> Result<(StatusCode, Json<BatchActivitiesResponse>), IntegrationApiError> {
    let ts_header = headers
        .get("x-daylog-timestamp")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.parse::<i64>().ok())
        .ok_or(IntegrationApiError::InvalidWebhookSignature)?;
    let sig_header = headers
        .get("x-daylog-signature")
        .and_then(|v| v.to_str().ok())
        .ok_or(IntegrationApiError::InvalidWebhookSignature)?;

    let row: Option<(Uuid, Option<String>)> =
        daylog_db::integrations::query_as(daylog_db::integrations::SQL_INTEGRATIONS_API_20)
            .bind(&source_slug)
            .fetch_optional(&pool)
            .await?;

    let Some((source_id, Some(secret))) = row else {
        return Err(IntegrationApiError::SourceNotFound);
    };

    verify_webhook_signature(
        &secret,
        ts_header,
        &body,
        sig_header,
        Utc::now().timestamp(),
    )?;

    let payload: BatchActivitiesRequest = serde_json::from_slice(&body).map_err(|e| {
        IntegrationApiError::ValidationFailed(format!("JSON webhook tidak valid: {e}"))
    })?;
    let idem_key = headers.get("idempotency-key").and_then(|v| v.to_str().ok());
    let svc = IntegrationApiService::new(&pool);
    let res = svc.ingest_batch(source_id, idem_key, payload).await?;
    Ok((StatusCode::ACCEPTED, Json(res)))
}

async fn api_openapi_json() -> Json<utoipa::openapi::OpenApi> {
    Json(build_openapi_spec())
}

pub fn build_integration_router(pool: PgPool) -> Router {
    Router::new()
        .route(
            "/api/v1/integrations/activities",
            post(api_ingest_activities),
        )
        .route(
            "/api/v1/integrations/activities/:external_id",
            patch(api_patch_activity).delete(api_delete_activity),
        )
        .route(
            "/api/v1/integrations/webhooks/:source_slug",
            post(api_receive_webhook),
        )
        .route("/api/v1/integrations/openapi.json", get(api_openapi_json))
        .with_state(pool)
}

#[derive(OpenApi)]
#[openapi(
    info(
        title = "Daylog Data Integration API",
        version = "1.0.0",
        description = "REST Push/Batch and HMAC-signed Webhook ingestion API for external Activity Items (PRD Section 19.3)."
    ),
    paths(
        api_ingest_activities,
        api_patch_activity,
        api_delete_activity,
        api_receive_webhook,
    ),
    components(schemas(
        EmployeeRef,
        ActivityPayload,
        BatchActivitiesRequest,
        PatchActivityRequest,
        DeleteActivityRequest,
        ActivityItemResult,
        BatchActivitiesResponse,
        ApiErrorBody,
        ApiErrorDetail,
    ))
)]
pub(super) struct IntegrationOpenApiDoc;

pub fn build_openapi_spec() -> utoipa::openapi::OpenApi {
    IntegrationOpenApiDoc::openapi()
}
