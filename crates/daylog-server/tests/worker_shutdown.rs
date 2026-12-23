use daylog_server::{state::ServerConfig, workers::WorkerRuntime};
use sqlx::PgPool;

#[sqlx::test(migrations = "../daylog-db/migrations")]
async fn worker_runtime_starts_and_shuts_down_cleanly(pool: PgPool) {
    let config = ServerConfig::default();
    let workers = WorkerRuntime::start(pool, config).await;
    assert_eq!(workers.task_count(), 4);
    workers.shutdown().await;
}
