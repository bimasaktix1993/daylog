use super::*;

#[derive(Debug, Deserialize)]
struct SearchHttpQuery {
    q: Option<String>,
    employee_id: Option<Uuid>,
    date_from: Option<NaiveDate>,
    date_to: Option<NaiveDate>,
    team_id: Option<Uuid>,
    dept_id: Option<Uuid>,
    branch_id: Option<Uuid>,
    tag: Option<String>,
    source: Option<String>,
    page: Option<i64>,
    per_page: Option<i64>,
}

#[derive(Debug, Deserialize)]
struct HistoryHttpQuery {
    end_date: Option<NaiveDate>,
    days: Option<i64>,
}

async fn api_search(
    State(pool): State<PgPool>,
    headers: HeaderMap,
    Query(q): Query<SearchHttpQuery>,
) -> Result<Json<SearchResponse>, SearchError> {
    let actor_id = headers
        .get("x-user-id")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| Uuid::parse_str(s.trim()).ok())
        .ok_or(SearchError::Unauthorized)?;

    let svc = SearchService::new(&pool);
    let res = svc
        .search(
            actor_id,
            SearchQuery {
                keyword: q.q,
                employee_id: q.employee_id,
                date_from: q.date_from,
                date_to: q.date_to,
                team_id: q.team_id,
                dept_id: q.dept_id,
                branch_id: q.branch_id,
                tag: q.tag,
                source_slug: q.source,
                page: q.page.unwrap_or(1),
                per_page: q.per_page.unwrap_or(DEFAULT_PER_PAGE),
            },
        )
        .await?;
    Ok(Json(res))
}

async fn api_history(
    State(pool): State<PgPool>,
    headers: HeaderMap,
    Path(user_id): Path<Uuid>,
    Query(q): Query<HistoryHttpQuery>,
) -> Result<Json<UserHistoryResponse>, SearchError> {
    let actor_id = headers
        .get("x-user-id")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| Uuid::parse_str(s.trim()).ok())
        .ok_or(SearchError::Unauthorized)?;

    let end_date = q.end_date.unwrap_or_else(|| Utc::now().date_naive());
    let svc = SearchService::new(&pool);
    let res = svc.get_history(actor_id, user_id, end_date, q.days).await?;
    Ok(Json(res))
}

pub fn build_search_router(pool: PgPool) -> Router {
    Router::new()
        .route("/api/v1/search", get(api_search))
        .route("/api/v1/history/:user_id", get(api_history))
        .with_state(pool)
}
