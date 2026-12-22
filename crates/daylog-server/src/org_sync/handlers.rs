use super::*;

pub async fn init_apalis_sync_storage(
    pool: &PgPool,
) -> Result<PostgresStorage<NusaworkSyncJob>, OrgSyncError> {
    let mut migrator = PostgresStorage::migrations();
    migrator.set_ignore_missing(true);
    migrator
        .run(pool)
        .await
        .map_err(|e| OrgSyncError::Apalis(e.to_string()))?;
    Ok(PostgresStorage::new(pool.clone()))
}

pub async fn enqueue_nusawork_sync_job(
    storage: &mut PostgresStorage<NusaworkSyncJob>,
    job: NusaworkSyncJob,
) -> Result<(), OrgSyncError> {
    storage
        .push(job)
        .await
        .map(|_| ())
        .map_err(|e| OrgSyncError::Apalis(e.to_string()))
}

struct AdminSyncState<C> {
    pool: PgPool,
    session_store: PostgresStore,
    connector: Arc<C>,
}

async fn handle_manual_sync<C: NusaworkConnector + 'static>(
    State(state): State<Arc<AdminSyncState<C>>>,
) -> Result<(StatusCode, Json<SyncReport>), StatusCode> {
    let service = NusaworkSyncService::new(&state.pool, &state.session_store);
    let report = service
        .sync_once(state.connector.as_ref(), SyncTriggerKind::Manual)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok((StatusCode::OK, Json(report)))
}

pub fn admin_org_sync_router<C>(
    pool: PgPool,
    session_store: PostgresStore,
    connector: Arc<C>,
) -> Router
where
    C: NusaworkConnector + 'static,
{
    let state = Arc::new(AdminSyncState {
        pool,
        session_store,
        connector,
    });
    Router::new()
        .route(
            "/api/admin/integrations/nusawork/sync",
            post(handle_manual_sync::<C>),
        )
        .with_state(state)
}
