use super::*;

#[derive(Debug, Deserialize)]
struct ComparatorHttpQuery {
    date: Option<NaiveDate>,
    include_holidays: Option<bool>,
    team_id: Option<Uuid>,
    dept_id: Option<Uuid>,
    branch_id: Option<Uuid>,
    seed: Option<u64>,
    sort: Option<SortMode>,
    format: Option<String>,
}

async fn api_get_comparator(
    State(pool): State<PgPool>,
    headers: HeaderMap,
    Query(q): Query<ComparatorHttpQuery>,
) -> Result<Response, ComparatorError> {
    let actor_id = headers
        .get("x-user-id")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| Uuid::parse_str(s.trim()).ok())
        .ok_or(ComparatorError::Unauthorized)?;

    let svc = ComparatorService::new(&pool);
    let matrix = svc
        .build_matrix(
            actor_id,
            ComparatorQuery {
                reference_date: q.date,
                include_holidays: q.include_holidays.unwrap_or(false),
                team_id: q.team_id,
                dept_id: q.dept_id,
                branch_id: q.branch_id,
                sort_mode: q.sort,
                seed: q.seed,
                ..Default::default()
            },
        )
        .await?;

    match q.format.as_deref() {
        Some("xlsx") => {
            let bytes = ComparatorService::export_xlsx(&matrix)?;
            Ok((
                StatusCode::OK,
                [(
                    header::CONTENT_TYPE,
                    "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
                )],
                bytes,
            )
                .into_response())
        }
        Some("pdf") => {
            let bytes = ComparatorService::export_pdf(&matrix)?;
            Ok((
                StatusCode::OK,
                [(header::CONTENT_TYPE, "application/pdf")],
                bytes,
            )
                .into_response())
        }
        _ => Ok(Json(matrix).into_response()),
    }
}

pub fn build_comparator_router(pool: PgPool) -> Router {
    Router::new()
        .route("/api/v1/comparator", get(api_get_comparator))
        .with_state(pool)
}
