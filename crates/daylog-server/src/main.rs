use std::time::Duration;

use daylog_server::{
    router::build_app,
    state::{AppState, ServerConfig},
};
use sqlx::postgres::PgPoolOptions;
use tokio::net::TcpListener;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let config = ServerConfig::from_env();
    let bind_addr = config.bind_addr();

    let pool = PgPoolOptions::new()
        .max_connections(10)
        .acquire_timeout(Duration::from_secs(10))
        .connect(&config.database_url)
        .await?;

    daylog_db::MIGRATOR.run(&pool).await?;

    let state = AppState::from_pool(pool).with_config(config);
    let app = build_app(state);

    let listener = TcpListener::bind(&bind_addr).await?;
    eprintln!("daylog-server listening on http://{bind_addr}");

    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await?;

    Ok(())
}

async fn shutdown_signal() {
    let _ = tokio::signal::ctrl_c().await;
}
