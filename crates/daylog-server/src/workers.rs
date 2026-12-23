use std::time::Duration;

use chrono::Utc;
use sqlx::PgPool;
use tokio::{sync::watch, task::JoinHandle};
use tracing::{info, warn};

use crate::{
    diary::{init_apalis_autolock_storage, DiaryService},
    org_sync::init_apalis_sync_storage,
    state::ServerConfig,
};

/// Coordinates background `apalis` queues and periodic schedulers with clean shutdown.
pub struct WorkerRuntime {
    shutdown_tx: watch::Sender<bool>,
    handles: Vec<(&'static str, JoinHandle<()>)>,
}

impl WorkerRuntime {
    /// Initializes `apalis` PostgreSQL storage and spawns coordinated background schedulers.
    pub async fn start(pool: PgPool, config: ServerConfig) -> Self {
        if let Err(err) = init_apalis_sync_storage(&pool).await {
            warn!(error = %err, "apalis sync storage initialization failed; continuing with scheduler");
        }
        if let Err(err) = init_apalis_autolock_storage(&pool).await {
            warn!(error = %err, "apalis autolock storage initialization failed; continuing with scheduler");
        }

        let (shutdown_tx, shutdown_rx) = watch::channel(false);
        let handles = vec![
            (
                "nusawork-sync-scheduler",
                spawn_periodic(
                    "nusawork-sync-scheduler",
                    Duration::from_secs(3600),
                    shutdown_rx.clone(),
                    || async {
                        info!("nusawork sync scheduler tick");
                    },
                ),
            ),
            (
                "diary-autolock-scheduler",
                spawn_autolock_scheduler(
                    pool.clone(),
                    config.default_timezone.clone(),
                    Duration::from_secs(900),
                    shutdown_rx.clone(),
                ),
            ),
            (
                "daily-reminder-scheduler",
                spawn_periodic(
                    "daily-reminder-scheduler",
                    Duration::from_secs(900),
                    shutdown_rx.clone(),
                    || async {
                        info!("daily reminder scheduler tick");
                    },
                ),
            ),
            (
                "pull-connectors-scheduler",
                spawn_periodic(
                    "pull-connectors-scheduler",
                    Duration::from_secs(1800),
                    shutdown_rx,
                    || async {
                        info!("scheduled pull connectors tick");
                    },
                ),
            ),
        ];

        info!(
            worker_count = handles.len(),
            "background worker runtime started"
        );
        Self {
            shutdown_tx,
            handles,
        }
    }

    /// Signals every background worker to stop and awaits completion (zero orphan tasks).
    pub async fn shutdown(self) {
        let _ = self.shutdown_tx.send(true);
        for (name, handle) in self.handles {
            match handle.await {
                Ok(()) => info!(worker = name, "background worker stopped cleanly"),
                Err(err) => warn!(worker = name, error = %err, "background worker task panicked"),
            }
        }
    }

    /// Returns the number of active background tasks managed by this runtime.
    pub fn task_count(&self) -> usize {
        self.handles.len()
    }
}

fn spawn_periodic<F, Fut>(
    name: &'static str,
    interval: Duration,
    mut shutdown_rx: watch::Receiver<bool>,
    task: F,
) -> JoinHandle<()>
where
    F: Fn() -> Fut + Send + 'static,
    Fut: std::future::Future<Output = ()> + Send + 'static,
{
    tokio::spawn(async move {
        let mut ticker = tokio::time::interval(interval);
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        // Consume initial immediate tick so startup stays lightweight.
        ticker.tick().await;
        loop {
            tokio::select! {
                _ = ticker.tick() => {
                    task().await;
                }
                changed = shutdown_rx.changed() => {
                    if changed.is_err() || *shutdown_rx.borrow() {
                        info!(worker = name, "shutdown signal received");
                        break;
                    }
                }
            }
        }
    })
}

fn spawn_autolock_scheduler(
    pool: PgPool,
    timezone: String,
    interval: Duration,
    mut shutdown_rx: watch::Receiver<bool>,
) -> JoinHandle<()> {
    tokio::spawn(async move {
        let mut ticker = tokio::time::interval(interval);
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        ticker.tick().await;
        let diary = DiaryService::new(&pool);
        loop {
            tokio::select! {
                _ = ticker.tick() => {
                    match diary.auto_lock_expired_entries(Utc::now(), &timezone).await {
                        Ok(locked) if locked > 0 => {
                            info!(locked_count = locked, "auto-locked expired published diary entries");
                        }
                        Ok(_) => {}
                        Err(err) => {
                            warn!(error = %err, "auto-lock scheduler failed");
                        }
                    }
                }
                changed = shutdown_rx.changed() => {
                    if changed.is_err() || *shutdown_rx.borrow() {
                        info!(worker = "diary-autolock-scheduler", "shutdown signal received");
                        break;
                    }
                }
            }
        }
    })
}
