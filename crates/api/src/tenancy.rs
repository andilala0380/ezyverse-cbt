//! Middleware `TenantResolver` (BE §5.2).
//!
//! Urutan per request:
//! 1. host dari header `Host`, huruf kecil, tanpa port;
//! 2. host konsol platform → [`RequestContext::Platform`];
//! 3. domain utama → [`RequestContext::Signup`];
//! 4. selain itu resolusi tenant ([`ResolveTenant`]: cache Dragonfly, lalu `tenant_domains`);
//! 5. host tidak dikenal → 404 `not_found` tanpa informasi tenant;
//! 6. klaim `tid` access token harus sama dengan tenant host → bila beda 401 `tenant_mismatch`;
//! 7. tenant `terminated` → 410; `suspended` diteruskan (dibatasi ABAC-03, F0-14).

use std::sync::Arc;

use application::ports::tenancy::{TenantDirectory, TenantHostCache};
use application::tenancy::{Bearer, ResolveError, ResolveTenant, TenantCtx};
use axum::extract::{Request, State};
use axum::http::HeaderMap;
use axum::http::header::{AUTHORIZATION, HOST};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use domain::tenant::TenantId;
use shared::error::{AppError, UnauthorizedCode};

use crate::auth::jwt::AccessTokenVerifier;
use crate::error::ApiError;

/// Konteks host, disisipkan sebagai extension di setiap request yang lolos resolver.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RequestContext {
    Tenant(TenantCtx),
    /// `PLATFORM_CONSOLE_HOST`.
    Platform,
    /// `PLATFORM_PRIMARY_DOMAIN`: pendaftaran mandiri.
    Signup,
}

/// Penanda di extension respons agar label metrik `tenant` terisi (BE §16).
#[derive(Debug, Clone, Copy)]
pub(crate) struct ResolvedTenant(pub TenantId);

#[derive(Clone)]
pub struct TenancyState<D, C> {
    resolve: ResolveTenant<D, C>,
    tokens: Arc<AccessTokenVerifier>,
    console_host: Option<String>,
    primary_domain: String,
}

impl<D, C> TenancyState<D, C> {
    pub fn new(
        resolve: ResolveTenant<D, C>,
        tokens: Arc<AccessTokenVerifier>,
        console_host: Option<&str>,
        primary_domain: &str,
    ) -> Self {
        Self {
            resolve,
            tokens,
            console_host: console_host.and_then(normalize_host),
            primary_domain: normalize_host(primary_domain).unwrap_or_default(),
        }
    }
}

/// Pasang dengan `axum::middleware::from_fn_with_state(state, resolve_tenant::<D, C>)`.
pub async fn resolve_tenant<D, C>(
    State(state): State<TenancyState<D, C>>,
    mut request: Request,
    next: Next,
) -> Response
where
    D: TenantDirectory + Clone + 'static,
    C: TenantHostCache + Clone + 'static,
{
    let ctx = match context(&state, request.headers()).await {
        Ok(ctx) => ctx,
        Err(err) => return ApiError(err).into_response(),
    };
    let tenant = match ctx {
        RequestContext::Tenant(t) => Some(t.tenant_id),
        RequestContext::Platform | RequestContext::Signup => None,
    };
    if let Some(tenant) = tenant {
        tracing::Span::current().record("tenant_id", tracing::field::display(tenant));
    }
    request.extensions_mut().insert(ctx);
    let mut response = next.run(request).await;
    if let Some(tenant) = tenant {
        response.extensions_mut().insert(ResolvedTenant(tenant));
    }
    response
}

async fn context<D, C>(
    state: &TenancyState<D, C>,
    headers: &HeaderMap,
) -> Result<RequestContext, AppError>
where
    D: TenantDirectory,
    C: TenantHostCache,
{
    let host = headers
        .get(HOST)
        .and_then(|value| value.to_str().ok())
        .and_then(normalize_host)
        .ok_or(AppError::not_found("host"))?;
    let bearer = bearer(headers, &state.tokens);

    let fixed = if state.console_host.as_deref() == Some(host.as_str()) {
        Some(RequestContext::Platform)
    } else if host == state.primary_domain {
        Some(RequestContext::Signup)
    } else {
        None
    };
    if let Some(ctx) = fixed {
        return if bearer.matches(None) {
            Ok(ctx)
        } else {
            Err(mismatch())
        };
    }

    state
        .resolve
        .execute(&host, bearer)
        .await
        .map(RequestContext::Tenant)
        .map_err(|err| match err {
            ResolveError::UnknownHost => AppError::not_found("host"),
            ResolveError::TenantMismatch => mismatch(),
            ResolveError::Terminated => AppError::Gone,
            ResolveError::Directory(source) => AppError::internal(source),
        })
}

fn mismatch() -> AppError {
    AppError::Unauthorized {
        code: UnauthorizedCode::TenantMismatch,
    }
}

/// `Authorization: Bearer <token>`. Token yang tidak sah diperlakukan seperti tidak ada.
fn bearer(headers: &HeaderMap, tokens: &AccessTokenVerifier) -> Bearer {
    headers
        .get(AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.trim().split_once(' '))
        .filter(|(scheme, _)| scheme.eq_ignore_ascii_case("bearer"))
        .and_then(|(_, token)| tokens.tenant_binding(token.trim()))
        .unwrap_or(Bearer::Absent)
}

/// Huruf kecil tanpa port (BE §5.2 langkah 1). `None` bila kosong.
fn normalize_host(raw: &str) -> Option<String> {
    let raw = raw.trim();
    let host = match raw.rsplit_once(':') {
        Some((host, port)) if !port.is_empty() && port.bytes().all(|b| b.is_ascii_digit()) => host,
        _ => raw,
    };
    (!host.is_empty()).then(|| host.to_ascii_lowercase())
}

#[cfg(test)]
mod tests {
    use super::normalize_host;

    #[test]
    fn host_dinormalisasi() {
        for (raw, want) in [
            ("Sekolah-A.GoSchool.id", Some("sekolah-a.goschool.id")),
            ("sekolah-a.goschool.id:8080", Some("sekolah-a.goschool.id")),
            (" sekolah-a.goschool.id ", Some("sekolah-a.goschool.id")),
            ("[::1]:8080", Some("[::1]")),
            ("[::1]", Some("[::1]")),
            ("host:", Some("host:")),
            ("", None),
            (":8080", None),
        ] {
            assert_eq!(normalize_host(raw).as_deref(), want, "{raw}");
        }
    }
}
