//! Registri rute (BE §9.9; Q-078, Q-079). Router `/api/v1` dan `/ws` hanya dapat dibangun dari
//! [`RouteTable`]: setiap rute wajib dideklarasikan sebelum handler-nya dipasang, dan tipe
//! [`Undeclared`] tidak punya `handler`, sehingga rute tanpa deklarasi tidak dapat dikompilasi.
//!
//! - [`Undeclared::public`]: tanpa access token.
//! - [`Undeclared::authenticated`]: wajib access token sah dan sesi aktif, tanpa izin (Q-078).
//! - [`Undeclared::perm`]: seperti `authenticated`, ditambah pemeriksaan RBAC kasar lewat
//!   [`RouteGuard`] (Q-079). Pemeriksaan atribut dan kebijakan ABAC tetap di use case.
//! - [`Undeclared::platform`]: hanya di host konsol, sesi pengguna platform aktif, dan peran
//!   platform yang mencakup peran rute (Q-100). Penolakan dicatat di `platform_audit_logs`.
//!
//! Rute `.authenticated()` di host konsol mengautentikasi pengguna platform bila [`Gate`] punya
//! [`PlatformConsole`]; handler yang hanya menerima [`Principal`](crate::auth::authenticator::Principal) tenant tetap menjawab 404.
//!
//! `cargo xtask check-routes` memastikan tidak ada `Router::route` di luar modul ini.

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use application::ports::authz::{self, Action, RouteGuard};
use axum::Router;
use axum::extract::{DefaultBodyLimit, FromRequestParts, Request, State};
use axum::handler::Handler;
use axum::http::request::Parts;
use axum::middleware::{Next, from_fn, from_fn_with_state};
use axum::response::{IntoResponse, Response};
use axum::routing::{MethodFilter, MethodRouter, on};
use domain::authz::catalog::perm;
use domain::platform::PlatformRole;
use shared::error::{AppError, DenyReason};

use crate::auth::authenticator::Authenticator;
use crate::auth::client::Client;
use crate::error::ApiError;
use crate::platform::PlatformConsole;
use crate::tenancy::RequestContext;

/// Metode HTTP sebuah rute.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verb {
    Get,
    Post,
    Put,
    Patch,
    Delete,
}

impl Verb {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Get => "GET",
            Self::Post => "POST",
            Self::Put => "PUT",
            Self::Patch => "PATCH",
            Self::Delete => "DELETE",
        }
    }

    fn filter(self) -> MethodFilter {
        match self {
            Self::Get => MethodFilter::GET,
            Self::Post => MethodFilter::POST,
            Self::Put => MethodFilter::PUT,
            Self::Patch => MethodFilter::PATCH,
            Self::Delete => MethodFilter::DELETE,
        }
    }
}

/// Deklarasi akses sebuah rute.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Access {
    Public,
    Authenticated,
    Permission(Action),
    /// Rute konsol platform (Q-100).
    Platform(PlatformRole),
}

/// Satu entri registri; dipakai suite `tests/authz` untuk memastikan setiap rute diuji.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RouteInfo {
    pub verb: Verb,
    pub path: &'static str,
    pub access: Access,
}

/// Rute yang belum dideklarasikan aksesnya.
#[must_use = "rute wajib dideklarasikan `.perm(…)`, `.public()`, atau `.authenticated()`"]
pub struct Undeclared {
    verb: Verb,
    path: &'static str,
}

impl Undeclared {
    fn declare(self, access: Access) -> Declared {
        Declared {
            info: RouteInfo {
                verb: self.verb,
                path: self.path,
                access,
            },
        }
    }

    /// Tanpa access token.
    pub fn public(self) -> Declared {
        self.declare(Access::Public)
    }

    /// Access token sah dan sesi aktif, tanpa izin (Q-078).
    pub fn authenticated(self) -> Declared {
        self.declare(Access::Authenticated)
    }

    /// Access token sah, sesi aktif, dan grant `action` pada cakupan apa pun (Q-079).
    pub fn perm(self, action: Action) -> Declared {
        self.declare(Access::Permission(action))
    }

    /// Host konsol, sesi pengguna platform aktif, dan peran yang mencakup `role` (Q-100).
    pub fn platform(self, role: PlatformRole) -> Declared {
        self.declare(Access::Platform(role))
    }
}

/// Rute yang sudah dideklarasikan; tinggal dipasang handler-nya.
#[must_use = "rute belum punya handler"]
pub struct Declared {
    info: RouteInfo,
}

impl Declared {
    pub fn handler<H, T, S>(self, handler: H) -> Route<S>
    where
        H: Handler<T, S>,
        T: 'static,
        S: Clone + Send + Sync + 'static,
    {
        Route {
            info: self.info,
            method: on(self.info.verb.filter(), handler),
        }
    }
}

pub fn get(path: &'static str) -> Undeclared {
    Undeclared {
        verb: Verb::Get,
        path,
    }
}

pub fn post(path: &'static str) -> Undeclared {
    Undeclared {
        verb: Verb::Post,
        path,
    }
}

pub fn put(path: &'static str) -> Undeclared {
    Undeclared {
        verb: Verb::Put,
        path,
    }
}

pub fn patch(path: &'static str) -> Undeclared {
    Undeclared {
        verb: Verb::Patch,
        path,
    }
}

pub fn delete(path: &'static str) -> Undeclared {
    Undeclared {
        verb: Verb::Delete,
        path,
    }
}

/// Rute lengkap: deklarasi dan handler.
pub struct Route<S> {
    info: RouteInfo,
    method: MethodRouter<S>,
}

impl<S: Clone + Send + Sync + 'static> Route<S> {
    /// Batas body request rute ini, menggantikan batas bawaan axum (2 MB).
    pub fn body_limit(mut self, bytes: usize) -> Self {
        self.method = self.method.layer(DefaultBodyLimit::max(bytes));
        self
    }
}

/// Registri rute ber-state `S`. Setelah `with_state`, tabel dari kelompok rute lain digabung
/// dengan [`RouteTable::merge`].
pub struct RouteTable<S = ()> {
    router: Router<S>,
    routes: Vec<RouteInfo>,
}

impl<S: Clone + Send + Sync + 'static> Default for RouteTable<S> {
    fn default() -> Self {
        Self::new()
    }
}

impl<S: Clone + Send + Sync + 'static> RouteTable<S> {
    pub fn new() -> Self {
        Self {
            router: Router::new(),
            routes: Vec::new(),
        }
    }

    pub fn register(mut self, route: Route<S>) -> Self {
        let method = match route.info.access {
            Access::Public => route.method,
            Access::Authenticated => route.method.route_layer(from_fn(require_session)),
            Access::Permission(action) => route
                .method
                .route_layer(from_fn_with_state(action, require_permission)),
            Access::Platform(role) => route.method.route_layer(from_fn_with_state(
                (role, route.info.path),
                require_platform,
            )),
        };
        self.router = self.router.route(route.info.path, method);
        self.routes.push(route.info);
        self
    }

    pub fn merge(mut self, other: Self) -> Self {
        self.router = self.router.merge(other.router);
        self.routes.extend(other.routes);
        self
    }

    pub fn with_state<S2>(self, state: S) -> RouteTable<S2> {
        RouteTable {
            router: self.router.with_state(state),
            routes: self.routes,
        }
    }

    pub fn routes(&self) -> &[RouteInfo] {
        &self.routes
    }
}

impl RouteTable {
    pub fn into_router(self) -> Router {
        self.router
    }
}

type Pending<'a> = Pin<Box<dyn Future<Output = Result<(), AppError>> + Send + 'a>>;

/// [`RouteGuard`] tanpa parameter tipe, agar [`Gate`] bertipe konkret.
trait PermitRoute: Send + Sync {
    fn permit<'a>(&'a self, who: &'a authz::Principal, action: Action) -> Pending<'a>;
}

impl<G: RouteGuard> PermitRoute for G {
    fn permit<'a>(&'a self, who: &'a authz::Principal, action: Action) -> Pending<'a> {
        Box::pin(self.permit_route(who, action))
    }
}

/// Dependensi middleware deklarasi rute. Dipasang sekali sebagai extension oleh
/// [`crate::router::router`].
#[derive(Clone)]
pub struct Gate {
    authenticator: Authenticator,
    guard: Arc<dyn PermitRoute>,
    platform: Option<PlatformConsole>,
}

impl Gate {
    pub fn new(authenticator: Authenticator, guard: impl RouteGuard + 'static) -> Self {
        Self {
            authenticator,
            guard: Arc::new(guard),
            platform: None,
        }
    }

    /// Autentikasi pengguna platform di host konsol (F0-18). Tanpanya rute konsol menjawab 404.
    #[must_use]
    pub fn with_platform(mut self, console: PlatformConsole) -> Self {
        self.platform = Some(console);
        self
    }
}

fn gate(parts: &Parts) -> Result<Gate, ApiError> {
    parts
        .extensions
        .get::<Gate>()
        .cloned()
        .ok_or_else(|| AppError::internal("Gate rute tidak terpasang").into())
}

/// Konsol platform bila request datang di host konsol dan [`Gate`] memilikinya.
fn console_for(parts: &Parts, gate: &Gate) -> Option<PlatformConsole> {
    let platform_host = matches!(
        parts.extensions.get::<RequestContext>(),
        Some(RequestContext::Platform)
    );
    gate.platform.clone().filter(|_| platform_host)
}

/// Mengautentikasi request dan menyimpan [`Principal`](crate::auth::authenticator::Principal) di extension untuk extractor handler.
/// Rute `answers:save` masih menerima sesi yang baru digantikan (Q-151, ADR-0016).
async fn permit(parts: &mut Parts, action: Action) -> Result<(), ApiError> {
    let gate = gate(parts)?;
    let principal = if action == perm::ANSWERS_SAVE {
        gate.authenticator.answer_principal(parts).await?
    } else {
        gate.authenticator.principal(parts).await?
    };
    parts.extensions.insert(principal);
    let Ok(Client(client)) = Client::from_request_parts(parts, &()).await;
    gate.guard
        .permit(&principal.actor(client.ip), action)
        .await
        .map_err(ApiError::from)
}

/// Sesi tenant, atau sesi pengguna platform di host konsol (Q-105).
async fn authenticate_session(parts: &mut Parts) -> Result<(), ApiError> {
    if let Some(console) = console_for(parts, &gate(parts)?) {
        let who = console.principal(parts).await?;
        parts.extensions.insert(who);
        return Ok(());
    }
    let principal = gate(parts)?.authenticator.principal(parts).await?;
    parts.extensions.insert(principal);
    Ok(())
}

async fn require_session(request: Request, next: Next) -> Response {
    let (mut parts, body) = request.into_parts();
    match authenticate_session(&mut parts).await {
        Ok(()) => next.run(Request::from_parts(parts, body)).await,
        Err(error) => error.into_response(),
    }
}

/// Rute konsol (Q-100): di luar host konsol 404 seperti host yang tidak dikenal.
async fn permit_platform(
    parts: &mut Parts,
    role: PlatformRole,
    path: &'static str,
) -> Result<(), ApiError> {
    let console = console_for(parts, &gate(parts)?).ok_or(AppError::not_found("host"))?;
    let who = console.principal(parts).await?;
    if !who.role.covers(role) {
        let Ok(Client(client)) = Client::from_request_parts(parts, &()).await;
        console.denied(&who, path, role, client.ip).await;
        return Err(AppError::Forbidden {
            reason: DenyReason::Forbidden,
            details: serde_json::Value::Null,
        }
        .into());
    }
    parts.extensions.insert(who);
    Ok(())
}

async fn require_platform(
    State((role, path)): State<(PlatformRole, &'static str)>,
    request: Request,
    next: Next,
) -> Response {
    let (mut parts, body) = request.into_parts();
    match permit_platform(&mut parts, role, path).await {
        Ok(()) => next.run(Request::from_parts(parts, body)).await,
        Err(error) => error.into_response(),
    }
}

async fn require_permission(
    State(action): State<Action>,
    request: Request,
    next: Next,
) -> Response {
    let (mut parts, body) = request.into_parts();
    match permit(&mut parts, action).await {
        Ok(()) => next.run(Request::from_parts(parts, body)).await,
        Err(error) => error.into_response(),
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use application::tenancy::TenantCtx;
    use axum::body::{Body, to_bytes};
    use axum::extract::Extension;
    use axum::http::header::AUTHORIZATION;
    use axum::http::{Request as HttpRequest, StatusCode};
    use domain::authz::catalog::permission;
    use domain::identity::SessionId;
    use domain::tenant::{TenantId, TenantStatus, TenantTimezone};
    use serde_json::{Value, json};
    use shared::error::{DenyReason, UnauthorizedCode};
    use tower::ServiceExt as _;
    use uuid::Uuid;

    use super::*;
    use crate::auth::authenticator::{ActiveSessions, Principal};
    use crate::auth::jwt::tests::{SECRET, token, tokens};
    use crate::tenancy::RequestContext;

    const A: &str = "0193a000-0000-7000-8000-00000000a001";

    /// Sesi selalu aktif; menghitung pemeriksaan.
    #[derive(Clone, Default)]
    struct Sessions(Arc<AtomicUsize>);

    impl ActiveSessions for Sessions {
        fn ensure_active(&self, _: TenantId, _: SessionId) -> Pending<'_> {
            self.0.fetch_add(1, Ordering::SeqCst);
            Box::pin(async { Ok(()) })
        }

        fn ensure_can_save_answers(&self, tenant: TenantId, session: SessionId) -> Pending<'_> {
            self.ensure_active(tenant, session)
        }
    }

    /// Sesi yang baru digantikan: hanya simpan jawaban yang masih diterima.
    struct Replaced;

    impl ActiveSessions for Replaced {
        fn ensure_active(&self, _: TenantId, _: SessionId) -> Pending<'_> {
            Box::pin(async {
                Err(AppError::Unauthorized {
                    code: UnauthorizedCode::SessionRevoked,
                })
            })
        }

        fn ensure_can_save_answers(&self, _: TenantId, _: SessionId) -> Pending<'_> {
            Box::pin(async { Ok(()) })
        }
    }

    /// Setiap izin dimiliki.
    struct Open;

    impl RouteGuard for Open {
        async fn permit_route(&self, _: &authz::Principal, _: Action) -> Result<(), AppError> {
            Ok(())
        }
    }

    /// Hanya `access:review` yang dimiliki.
    struct Guard;

    impl RouteGuard for Guard {
        async fn permit_route(&self, _: &authz::Principal, action: Action) -> Result<(), AppError> {
            if action == perm::ACCESS_REVIEW {
                Ok(())
            } else {
                Err(AppError::Forbidden {
                    reason: DenyReason::Forbidden,
                    details: json!({ "permission": action.key }),
                })
            }
        }
    }

    async fn ok() -> &'static str {
        "ok"
    }

    async fn who(principal: Principal) -> String {
        principal.user.to_string()
    }

    fn action(key: &str) -> Action {
        permission(key).expect("izin katalog")
    }

    fn table() -> RouteTable<Authenticator> {
        RouteTable::new()
            .register(get("/publik").public().handler(ok))
            .register(get("/masuk").authenticated().handler(who))
            .register(post("/masuk").authenticated().handler(ok))
            .register(get("/tinjau").perm(perm::ACCESS_REVIEW).handler(ok))
            .register(get("/kelola").perm(action("users:manage")).handler(ok))
    }

    fn app(sessions: &Sessions) -> Router {
        app_with(table(), sessions.clone(), Guard)
    }

    fn app_with(
        table: RouteTable<Authenticator>,
        sessions: impl ActiveSessions + 'static,
        guard: impl RouteGuard + 'static,
    ) -> Router {
        let authenticator = Authenticator::with_sessions(Arc::new(tokens()), sessions);
        let ctx = RequestContext::Tenant(TenantCtx {
            tenant_id: TenantId::from_uuid(Uuid::parse_str(A).expect("uuid")),
            status: TenantStatus::Active,
            timezone: TenantTimezone::Wib,
            settings_version: 1,
        });
        table
            .with_state(authenticator.clone())
            .into_router()
            .layer(Extension(Gate::new(authenticator, guard)))
            .layer(Extension(ctx))
    }

    async fn call(app: Router, method: &str, path: &str, auth: bool) -> (StatusCode, Value) {
        let mut request = HttpRequest::builder().method(method).uri(path);
        if auth {
            let bearer = token(SECRET, json!({ "tid": A }));
            request = request.header(AUTHORIZATION, format!("Bearer {bearer}"));
        }
        let response = app
            .oneshot(request.body(Body::empty()).expect("request"))
            .await
            .expect("router");
        let status = response.status();
        let body = to_bytes(response.into_body(), 64 * 1024)
            .await
            .expect("body");
        let json = serde_json::from_slice(&body)
            .unwrap_or_else(|_| Value::String(String::from_utf8_lossy(&body).into_owned()));
        (status, json)
    }

    #[tokio::test]
    async fn rute_publik_dilayani_tanpa_token() {
        let sessions = Sessions::default();
        let (status, body) = call(app(&sessions), "GET", "/publik", false).await;
        assert_eq!((status, body), (StatusCode::OK, json!("ok")));
        assert_eq!(sessions.0.load(Ordering::SeqCst), 0);
    }

    #[tokio::test]
    async fn rute_terautentikasi_tanpa_token_401_tanpa_menjalankan_handler() {
        let sessions = Sessions::default();
        for (method, path) in [("GET", "/masuk"), ("POST", "/masuk"), ("GET", "/tinjau")] {
            let (status, body) = call(app(&sessions), method, path, false).await;
            assert_eq!(status, StatusCode::UNAUTHORIZED, "{method} {path}");
            assert_eq!(body["code"], "token_expired", "{method} {path}");
        }
    }

    #[tokio::test]
    async fn principal_dari_middleware_dipakai_ulang_handler() {
        let sessions = Sessions::default();
        let (status, body) = call(app(&sessions), "GET", "/masuk", true).await;
        assert_eq!(
            (status, body),
            (
                StatusCode::OK,
                json!("0193a000-0000-7000-8000-000000000101")
            )
        );
        assert_eq!(
            sessions.0.load(Ordering::SeqCst),
            1,
            "sesi diperiksa sekali"
        );
    }

    #[tokio::test]
    async fn rute_berizin_lolos_bila_guard_mengizinkan() {
        let sessions = Sessions::default();
        let (status, _) = call(app(&sessions), "GET", "/tinjau", true).await;
        assert_eq!(status, StatusCode::OK);
    }

    #[tokio::test]
    async fn rute_berizin_403_bila_guard_menolak() {
        let sessions = Sessions::default();
        let (status, body) = call(app(&sessions), "GET", "/kelola", true).await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        assert_eq!(body["code"], "forbidden");
        assert_eq!(body["details"]["permission"], "users:manage");
    }

    /// Q-151: kelonggaran sesi yang digantikan hanya untuk `answers:save`.
    #[tokio::test]
    async fn sesi_yang_digantikan_hanya_dapat_menyimpan_jawaban() {
        let table = || {
            RouteTable::new()
                .register(put("/jawaban").perm(perm::ANSWERS_SAVE).handler(who))
                .register(post("/kumpul").perm(perm::EXAMS_SUBMIT).handler(ok))
                .register(get("/paper").perm(perm::EXAMS_TAKE).handler(ok))
                .register(get("/masuk").authenticated().handler(ok))
        };
        let (status, _) = call(app_with(table(), Replaced, Open), "PUT", "/jawaban", true).await;
        assert_eq!(status, StatusCode::OK);
        for (method, path) in [("POST", "/kumpul"), ("GET", "/paper"), ("GET", "/masuk")] {
            let (status, body) = call(app_with(table(), Replaced, Open), method, path, true).await;
            assert_eq!(status, StatusCode::UNAUTHORIZED, "{method} {path}");
            assert_eq!(body["code"], "session_revoked", "{method} {path}");
        }
    }

    #[tokio::test]
    async fn tanpa_gate_galat_internal() {
        let sessions = Sessions::default();
        let authenticator = Authenticator::with_sessions(Arc::new(tokens()), sessions);
        let app = table().with_state(authenticator).into_router();
        let (status, _) = call(app, "GET", "/masuk", true).await;
        assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    }

    #[test]
    fn registri_mencatat_setiap_entri() {
        let routes = table().routes().to_vec();
        assert_eq!(
            routes,
            [
                RouteInfo {
                    verb: Verb::Get,
                    path: "/publik",
                    access: Access::Public
                },
                RouteInfo {
                    verb: Verb::Get,
                    path: "/masuk",
                    access: Access::Authenticated
                },
                RouteInfo {
                    verb: Verb::Post,
                    path: "/masuk",
                    access: Access::Authenticated
                },
                RouteInfo {
                    verb: Verb::Get,
                    path: "/tinjau",
                    access: Access::Permission(perm::ACCESS_REVIEW)
                },
                RouteInfo {
                    verb: Verb::Get,
                    path: "/kelola",
                    access: Access::Permission(action("users:manage"))
                },
            ]
        );
    }
}
