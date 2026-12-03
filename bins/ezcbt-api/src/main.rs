//! REST /api/v1 dan gateway WebSocket /ws. Main tipis: hanya merakit dependensi (BE §2.1).

use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;

use anyhow::Context;
use api::auth::jwt::AccessTokenVerifier;
use api::router::router;
use api::tenancy::TenancyState;
use application::tenancy::{GetTenantProfile, ResolveTenant};
use infrastructure::dragonfly::{self, DragonflyHostCache};
use infrastructure::observability::{self, ObservabilityConfig};
use infrastructure::postgres::{PgTenantDirectory, connect_pool};
use shared::config::ApiConfig;
use tokio::net::TcpListener;

fn main() -> ExitCode {
    // Konfigurasi dibaca paling awal: nilai wajib yang kosong menghentikan proses (BE §4).
    let config = match ApiConfig::from_env() {
        Ok(config) => config,
        Err(error) => {
            eprintln!("{error}");
            return ExitCode::FAILURE;
        }
    };
    let runtime = match tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime,
        Err(error) => {
            eprintln!("runtime tokio gagal dibuat: {error}");
            return ExitCode::FAILURE;
        }
    };
    match runtime.block_on(run(config)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("ezcbt-api berhenti: {error:#}");
            ExitCode::FAILURE
        }
    }
}

async fn run(config: ApiConfig) -> anyhow::Result<()> {
    let _observability = observability::init(ObservabilityConfig {
        service_name: "ezcbt-api",
        log_filter: &config.common.log_filter,
        otlp_endpoint: config.common.otlp_endpoint.as_deref(),
        metrics_listen_addr: config.common.metrics_listen_addr,
    })
    .context("observability gagal dipasang")?;

    let pool = connect_pool(
        config.database.url.expose(),
        config.database.max_connections,
        config.database.min_connections,
    )
    .await
    .context("gagal terhubung ke PostgreSQL sebagai ezcbt_app")?;
    let dragonfly = dragonfly::connect(
        config.dragonfly_url.expose(),
        Duration::from_millis(config.dragonfly_command_timeout_ms),
    )
    .await
    .context("gagal terhubung ke Dragonfly")?;

    let directory = PgTenantDirectory::new(pool);
    let cache = DragonflyHostCache::new(dragonfly, config.tenant_host_cache_ttl_secs);
    let tokens = AccessTokenVerifier::new(config.jwt.access_secret.expose().as_bytes())
        .context("JWT_ACCESS_SECRET tidak valid")?;
    let tenancy = TenancyState::new(
        ResolveTenant::new(directory.clone(), cache),
        Arc::new(tokens),
        config.platform.console_host.as_deref(),
        &config.platform.primary_domain,
    );
    let app = router(tenancy, GetTenantProfile::new(directory));

    let listener = TcpListener::bind(config.listen_addr)
        .await
        .with_context(|| format!("gagal mendengar di {}", config.listen_addr))?;
    tracing::info!(addr = %config.listen_addr, "ezcbt-api siap");
    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await
        .context("server HTTP berhenti dengan galat")
}

/// Ctrl+C, atau SIGTERM dari pengelola proses.
async fn shutdown_signal() {
    let ctrl_c = async {
        if let Err(error) = tokio::signal::ctrl_c().await {
            tracing::error!(%error, "sinyal Ctrl+C tidak bisa dipasang");
            std::future::pending::<()>().await;
        }
    };
    #[cfg(unix)]
    let terminate = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut signal) => {
                signal.recv().await;
            }
            Err(error) => {
                tracing::error!(%error, "sinyal SIGTERM tidak bisa dipasang");
                std::future::pending::<()>().await;
            }
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();
    tokio::select! {
        () = ctrl_c => {},
        () = terminate => {},
    }
    tracing::info!("ezcbt-api berhenti: menunggu request yang sedang berjalan");
}
