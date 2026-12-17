//! Composition root `ezcbt-api` (BE §2.1): merakit adapter, use case, dan registri rute (BE §9.9)
//! dari koneksi yang sudah dibuka. Dipakai `main`, uji E2E, dan suite `tests/authz`, sehingga
//! semuanya menjalankan tabel rute yang sama dengan produksi.

use std::sync::Arc;

use api::access::{self, AccessState};
use api::access_manage::{self, ManageState};
use api::auth::jwt::Tokens;
use api::auth::routes::{self, AuthState};
use api::bootstrap;
use api::router::router;
use api::routing::{Gate, RouteInfo};
use api::tenancy::TenancyState;
use api::ws::{self, Hub, HubConfig, WsState};
use application::access::ManageAccess;
use application::realtime::Realtime;
use application::tenancy::{GetTenantProfile, ResolveTenant};
use axum::Router;
use infrastructure::cedar::{
    CedarAccessCatalog, CedarAccessReview, CedarAuthorizer, PolicyLibrary,
};
use infrastructure::dragonfly::{
    DragonflyClient, DragonflyGrantCache, DragonflyHostCache, DragonflyLoginCounter,
    DragonflyMessages, DragonflyPublisher, DragonflyRevocations, DragonflySessionRegistry,
    DragonflySubscriber, DragonflyWsTickets,
};
use infrastructure::login_limiter::LoginLimiter;
use infrastructure::password::PasswordHasher;
use infrastructure::postgres::{
    LocalPasswordProvider, PgLoginAttempts, PgPolicyModeStore, PgPool, PgRbacStore,
    PgSessionRoleStore, PgSessionStore, PgTenantDirectory,
};

/// Koneksi dan konfigurasi yang sudah divalidasi.
pub struct Deps<'a> {
    /// Terhubung sebagai `ezcbt_app`.
    pub pool: PgPool,
    pub dragonfly: DragonflyClient,
    pub subscriber: DragonflySubscriber,
    pub messages: DragonflyMessages,
    /// Skema dan kebijakan Cedar yang sudah di-parse dan divalidasi (BE §9.7, ADR-0009).
    pub policies: Arc<PolicyLibrary>,
    pub hasher: PasswordHasher,
    pub tokens: Arc<Tokens>,
    pub hub: HubConfig,
    pub tenant_host_cache_ttl_secs: u64,
    pub console_host: Option<&'a str>,
    pub primary_domain: &'a str,
}

/// Aplikasi yang siap dilayani.
pub struct App {
    pub router: Router,
    /// Hub WebSocket; dikosongkan saat node berhenti (BE §19.4).
    pub hub: Hub,
    /// Entri registri rute, untuk suite `tests/authz`.
    pub routes: Vec<RouteInfo>,
}

/// Merakit aplikasi. Harus dipanggil di dalam runtime tokio: hub mulai membaca pesan Dragonfly.
pub fn app(deps: Deps<'_>) -> App {
    let Deps {
        pool,
        dragonfly,
        subscriber,
        messages,
        policies,
        hasher,
        tokens,
        hub,
        tenant_host_cache_ttl_secs,
        console_host,
        primary_domain,
    } = deps;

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
    let hub = Hub::new(realtime, subscriber, hub);
    tokio::spawn(hub.clone().run(messages));

    // Satu `CedarAuthorizer` (beserta cache PolicySet-nya) untuk use case dan deklarasi rute.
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
    let gate = Gate::new(auth.authenticator(), Arc::clone(&authorizer));
    let manage = ManageState::new(
        ManageAccess::new(
            CedarAccessCatalog::new(pool.clone(), Arc::clone(&policies)),
            PgRbacStore::new(pool.clone()),
            PgPolicyModeStore::new(pool.clone(), Arc::clone(&policies)),
            DragonflyPublisher::new(dragonfly.clone()),
            Arc::clone(&authorizer),
        ),
        auth.authenticator(),
    );
    let review = AccessState::new(
        CedarAccessReview::new(pool.clone(), policies),
        authorizer,
        auth.authenticator(),
    );
    let realtime_routes = ws::routes(WsState::new(hub.clone(), auth.authenticator()));

    let directory = PgTenantDirectory::new(pool);
    let table = bootstrap::routes(GetTenantProfile::new(directory.clone()))
        .merge(routes::routes(auth))
        .merge(access::routes(review))
        .merge(access_manage::routes(manage))
        .merge(realtime_routes);
    let route_list = table.routes().to_vec();

    let cache = DragonflyHostCache::new(dragonfly, tenant_host_cache_ttl_secs);
    let tenancy = TenancyState::new(
        ResolveTenant::new(directory, cache),
        tokens,
        console_host,
        primary_domain,
    );
    App {
        router: router(tenancy, gate, table),
        hub,
        routes: route_list,
    }
}
