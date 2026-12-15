//! REST /api/v1 dan gateway WebSocket /ws. Main tipis: hanya merakit dependensi (BE §2.1).

use std::net::SocketAddr;
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;

use anyhow::Context;
use api::access::{self, AccessState};
use api::auth::jwt::Tokens;
use api::auth::routes::{AuthState, routes};
use api::router::router;
use api::tenancy::TenancyState;
use api::ws::{self, Hub, HubConfig, WsState};
use application::realtime::Realtime;
use application::tenancy::{GetTenantProfile, ResolveTenant};
use infrastructure::cedar::{CedarAccessReview, CedarAuthorizer, PolicyLibrary};
use infrastructure::dragonfly::{
    self, DragonflyGrantCache, DragonflyHostCache, DragonflyLoginCounter, DragonflyPublisher,
    DragonflyRevocations, DragonflySessionRegistry, DragonflyWsTickets,
};
use infrastructure::login_limiter::LoginLimiter;
use infrastructure::observability::{self, ObservabilityConfig};
use infrastructure::password::PasswordHasher;
use infrastructure::postgres::{
    LocalPasswordProvider, PgLoginAttempts, PgSessionRoleStore, PgSessionStore, PgTenantDirectory,
    connect_pool,
};
use shared::config::ApiConfig;
use tokio::net::TcpListener;
use tokio::sync::watch;

/// Batas tunggu koneksi WebSocket berkurang saat node berhenti (BE §19.4).
const WS_DRAIN_TIMEOUT: Duration = Duration::from_secs(60);

fn main() -> ExitCode {
    // `ezcbt-api openapi`: cetak dokumen OpenAPI tanpa konfigurasi (dipakai `cargo xtask gen-openapi`).
    if std::env::args().nth(1).as_deref() == Some("openapi") {
        return match api::openapi::json() {
            Ok(text) => {
                print!("{text}");
                ExitCode::SUCCESS
            }
            Err(error) => {
                eprintln!("dokumen OpenAPI gagal dibuat: {error}");
                ExitCode::FAILURE
            }
        };
    }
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

    // Skema dan kebijakan Cedar di-parse dan divalidasi sekali saat start (BE §9.7, ADR-0009);
    // kebijakan tidak sah menghentikan proses. `GET /auth/me` (F0-16) dan tinjauan akses (F0-17)
    // memakai satu `CedarAuthorizer`; extractor `.perm()` menyusul di F0-15.
    let policies = Arc::new(PolicyLibrary::embedded().context("kebijakan Cedar tidak sah")?);

    let pool = connect_pool(
        config.database.url.expose(),
        config.database.max_connections,
        config.database.min_connections,
    )
    .await
    .context("gagal terhubung ke PostgreSQL sebagai ezcbt_app")?;
    let command_timeout = Duration::from_millis(config.dragonfly_command_timeout_ms);
    let dragonfly = dragonfly::connect(config.dragonfly_url.expose(), command_timeout)
        .await
        .context("gagal terhubung ke Dragonfly")?;
    let (subscriber, messages) =
        dragonfly::subscriber(config.dragonfly_url.expose(), command_timeout)
            .await
            .context("subscriber Dragonfly gagal dibuka")?;

    let hasher = PasswordHasher::new(&config.password_hash)
        .await
        .context("PASSWORD_HASH_* tidak valid")?;
    let tokens = Arc::new(Tokens::new(&config.jwt).context("JWT_*_SECRET tidak valid")?);
    let sessions = PgSessionStore::new(pool.clone());
    let registry = DragonflySessionRegistry::new(dragonfly.clone(), tokens.refresh_ttl());
    let realtime = Realtime::new(
        DragonflyWsTickets::new(dragonfly.clone()),
        sessions.clone(),
        DragonflyRevocations::new(dragonfly.clone()),
        registry.clone(),
        PgSessionRoleStore::new(pool.clone()),
        sessions.clone(),
    );
    let hub = Hub::new(
        realtime,
        subscriber,
        HubConfig::new(config.ws_outbound_queue),
    );
    tokio::spawn(hub.clone().run(messages));
    let authorizer = Arc::new(CedarAuthorizer::new(
        pool.clone(),
        DragonflyGrantCache::new(dragonfly.clone()),
        Arc::clone(&policies),
    ));
    let auth = AuthState::new(
        LocalPasswordProvider::new(pool.clone(), hasher),
        LoginLimiter::new(
            DragonflyLoginCounter::new(dragonfly.clone()),
            PgLoginAttempts::new(pool.clone()),
        ),
        sessions,
        DragonflyRevocations::new(dragonfly.clone()),
        registry,
        DragonflyPublisher::new(dragonfly.clone()),
        Arc::clone(&tokens),
        PgSessionRoleStore::new(pool.clone()),
        Arc::clone(&authorizer),
    );
    let review = AccessState::new(
        CedarAccessReview::new(pool.clone(), policies),
        authorizer,
        auth.authenticator(),
    );
    let realtime_routes = ws::routes(WsState::new(hub.clone(), auth.authenticator()));

    let directory = PgTenantDirectory::new(pool);
    let cache = DragonflyHostCache::new(dragonfly, config.tenant_host_cache_ttl_secs);
    let tenancy = TenancyState::new(
        ResolveTenant::new(directory.clone(), cache),
        tokens,
        config.platform.console_host.as_deref(),
        &config.platform.primary_domain,
    );
    let app = router(
        tenancy,
        GetTenantProfile::new(directory),
        routes(auth)
            .merge(access::routes(review))
            .merge(realtime_routes),
    );

    let listener = TcpListener::bind(config.listen_addr)
        .await
        .with_context(|| format!("gagal mendengar di {}", config.listen_addr))?;
    tracing::info!(addr = %config.listen_addr, "ezcbt-api siap");
    let (stop, stopped) = watch::channel(false);
    tokio::spawn(async move {
        shutdown_signal().await;
        let _ = stop.send(true);
    });
    // Alamat soket dipakai sebagai IP klien bila tidak ada X-Forwarded-For (Q-053).
    let server = axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(until(stopped.clone()));
    // Koneksi WebSocket sudah lepas dari server HTTP setelah upgrade, jadi dikosongkan hub
    // bersamaan dengan berhentinya listener (BE §19.4, Q-090).
    let drain = async {
        until(stopped).await;
        hub.drain(WS_DRAIN_TIMEOUT).await;
    };
    let (served, ()) = tokio::join!(server.into_future(), drain);
    served.context("server HTTP berhenti dengan galat")
}

async fn until(mut stopped: watch::Receiver<bool>) {
    let _ = stopped.wait_for(|stopped| *stopped).await;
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
