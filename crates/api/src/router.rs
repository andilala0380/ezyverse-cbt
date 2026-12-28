//! Perakitan router `/api/v1` (BE §6.4).
//!
//! Lapisan dari luar ke dalam: `observe_http` (span + metrik), `localize_errors` (bahasa pesan
//! galat), lalu `resolve_tenant`. Rute hanya berasal dari registri [`RouteTable`] (BE §9.9); [`Gate`]
//! dipasang sebagai extension untuk middleware deklarasi rute.

use application::ports::tenancy::{TenantDirectory, TenantHostCache};
use axum::middleware::{from_fn, from_fn_with_state};
use axum::{Extension, Router};

use crate::error::localize_errors;
use crate::observability::observe_http;
use crate::routing::{Gate, RouteTable};
use crate::tenancy::{TenancyState, resolve_tenant};

/// `routes`: gabungan registri semua kelompok rute.
pub fn router<D, C>(tenancy: TenancyState<D, C>, gate: Gate, routes: RouteTable) -> Router
where
    D: TenantDirectory + Clone + 'static,
    C: TenantHostCache + Clone + 'static,
{
    routes
        .into_router()
        .layer(Extension(gate))
        .layer(from_fn_with_state(tenancy, resolve_tenant::<D, C>))
        .layer(from_fn(localize_errors))
        .layer(from_fn(observe_http))
}

#[cfg(test)]
mod tests {
    use std::future::Future;
    use std::pin::Pin;
    use std::sync::Arc;

    use application::ports::authz::{self, RouteGuard};
    use application::ports::tenancy::{DirectoryError, HostTenant, TenantProfile};
    use application::tenancy::{GetTenantProfile, ResolveTenant, TenantCtx};
    use axum::body::{Body, to_bytes};
    use axum::http::header::{AUTHORIZATION, HOST};
    use axum::http::{Request, StatusCode};
    use domain::identity::SessionId;
    use domain::tenant::{TenantId, TenantStatus, TenantTimezone};
    use serde_json::{Value, json};
    use shared::error::AppError;
    use tower::ServiceExt as _;
    use uuid::Uuid;

    use super::*;
    use crate::auth::authenticator::{ActiveSessions, Authenticator};
    use crate::auth::jwt::tests::{SECRET, token, tokens};
    use crate::bootstrap;
    use crate::tenancy::ResolvedTenant;

    const A: &str = "0193a000-0000-7000-8000-00000000a001";
    const B: &str = "0193a000-0000-7000-8000-00000000b001";
    const T: &str = "0193a000-0000-7000-8000-00000000c001";

    fn id(raw: &str) -> TenantId {
        TenantId::from_uuid(Uuid::parse_str(raw).expect("uuid"))
    }

    /// Direktori tiruan: `a.test` (aktif), `b.test` (ditangguhkan), `t.test` (diakhiri).
    #[derive(Clone)]
    struct Fake;

    impl TenantDirectory for Fake {
        async fn find_by_host(&self, host: &str) -> Result<Option<HostTenant>, DirectoryError> {
            let (tenant, status, timezone) = match host {
                "a.test" => (A, TenantStatus::Active, TenantTimezone::Wib),
                "b.test" => (B, TenantStatus::Suspended, TenantTimezone::Wita),
                "t.test" => (T, TenantStatus::Terminated, TenantTimezone::Wit),
                _ => return Ok(None),
            };
            Ok(Some(HostTenant {
                tenant_id: id(tenant),
                status,
                timezone,
            }))
        }

        async fn settings_version(&self, _: TenantId) -> Result<u64, DirectoryError> {
            Ok(1)
        }

        async fn profile(&self, tenant: TenantId) -> Result<TenantProfile, DirectoryError> {
            Ok(TenantProfile {
                name: format!("Sekolah {tenant}"),
                default_language: "id".to_owned(),
                accent_color: Some("#0055aa".to_owned()),
            })
        }
    }

    impl TenantHostCache for Fake {
        async fn get(&self, _: &str) -> Option<TenantCtx> {
            None
        }

        async fn put(&self, _: &str, _: &TenantCtx) {}

        async fn evict(&self, _: &str) {}
    }

    impl ActiveSessions for Fake {
        fn ensure_active(
            &self,
            _: TenantId,
            _: SessionId,
        ) -> Pin<Box<dyn Future<Output = Result<(), AppError>> + Send + '_>> {
            Box::pin(async { Ok(()) })
        }

        fn ensure_can_save_answers(
            &self,
            tenant: TenantId,
            session: SessionId,
        ) -> Pin<Box<dyn Future<Output = Result<(), AppError>> + Send + '_>> {
            self.ensure_active(tenant, session)
        }
    }

    impl RouteGuard for Fake {
        async fn permit_route(
            &self,
            _: &authz::Principal,
            _: authz::Action,
        ) -> Result<(), AppError> {
            Ok(())
        }
    }

    fn app() -> Router {
        let tenancy = TenancyState::new(
            ResolveTenant::new(Fake, Fake),
            Arc::new(tokens()),
            Some("Konsol.Test"),
            "daftar.test",
        );
        let gate = Gate::new(Authenticator::with_sessions(Arc::new(tokens()), Fake), Fake);
        router(
            tenancy,
            gate,
            bootstrap::routes(GetTenantProfile::new(Fake), "Konsol.Test:443"),
        )
    }

    async fn call(
        host: Option<&str>,
        token: Option<&str>,
    ) -> (StatusCode, Value, Option<TenantId>) {
        let mut request = Request::get("/api/v1/bootstrap");
        if let Some(host) = host {
            request = request.header(HOST, host);
        }
        if let Some(token) = token {
            request = request.header(AUTHORIZATION, format!("Bearer {token}"));
        }
        let response = app()
            .oneshot(request.body(Body::empty()).expect("request"))
            .await
            .expect("router");
        let status = response.status();
        let tenant = response.extensions().get::<ResolvedTenant>().map(|t| t.0);
        let body = to_bytes(response.into_body(), 64 * 1024)
            .await
            .expect("body");
        let json = serde_json::from_slice(&body).unwrap_or(Value::Null);
        (status, json, tenant)
    }

    fn version() -> &'static str {
        env!("CARGO_PKG_VERSION")
    }

    #[tokio::test]
    async fn bootstrap_host_tenant() {
        let (status, body, tenant) = call(Some("A.Test:8080"), None).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(
            body,
            json!({
                "kind": "tenant",
                "build_version": version(),
                "tenant": {
                    "name": format!("Sekolah {A}"),
                    "logo_url": null,
                    "timezone": "Asia/Jakarta",
                    "default_language": "id",
                    "accent_color": "#0055aa",
                },
                "console_host": "konsol.test",
            })
        );
        assert_eq!(tenant, Some(id(A)), "label metrik tenant");
    }

    #[tokio::test]
    async fn bootstrap_host_platform_dan_pendaftaran() {
        for (host, kind) in [("konsol.test", "platform"), ("daftar.test", "signup")] {
            let (status, body, tenant) = call(Some(host), None).await;
            assert_eq!(status, StatusCode::OK, "{host}");
            assert_eq!(
                body,
                json!({ "kind": kind, "build_version": version(), "tenant": null, "console_host": null })
            );
            assert_eq!(tenant, None);
        }
    }

    #[tokio::test]
    async fn host_tak_dikenal_atau_kosong_404_netral() {
        for host in [Some("x.test"), None] {
            let (status, body, _) = call(host, None).await;
            assert_eq!(status, StatusCode::NOT_FOUND, "{host:?}");
            assert_eq!(body["code"], "not_found");
            assert_eq!(body["details"], json!({ "entity": "host" }));
        }
    }

    #[tokio::test]
    async fn token_tenant_lain_401_tenant_mismatch() {
        let expired_a = token(SECRET, json!({ "tid": A, "exp": 1 }));
        let platform = token(SECRET, json!({}));
        let b = token(SECRET, json!({ "tid": B }));
        for (host, token) in [
            ("b.test", token(SECRET, json!({ "tid": A }))),
            ("b.test", expired_a),
            ("a.test", platform.clone()),
            ("konsol.test", b.clone()),
            ("daftar.test", b),
        ] {
            let (status, body, tenant) = call(Some(host), Some(&token)).await;
            assert_eq!(status, StatusCode::UNAUTHORIZED, "{host}");
            assert_eq!(body["code"], "tenant_mismatch", "{host}");
            assert_eq!(tenant, None);
        }
        let (status, _, _) = call(Some("konsol.test"), Some(&platform)).await;
        assert_eq!(status, StatusCode::OK, "token platform di host konsol");
    }

    #[tokio::test]
    async fn token_sendiri_atau_tidak_sah_diteruskan() {
        let own = token(SECRET, json!({ "tid": A }));
        let forged = token(b"rahasia-palsu-0123456789abcdef-xyz", json!({ "tid": B }));
        for token in [own, forged] {
            let (status, body, _) = call(Some("a.test"), Some(&token)).await;
            assert_eq!(status, StatusCode::OK);
            assert_eq!(body["kind"], "tenant");
        }
    }

    #[tokio::test]
    async fn status_tenant() {
        let (status, body, _) = call(Some("t.test"), None).await;
        assert_eq!(status, StatusCode::GONE);
        assert_eq!(body["code"], "tenant_terminated");

        let (status, body, _) = call(Some("b.test"), None).await;
        assert_eq!(status, StatusCode::OK, "ditangguhkan tetap dilayani");
        assert_eq!(body["tenant"]["timezone"], "Asia/Makassar");
    }
}
