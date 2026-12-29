//! `POST /api/v1/ws/ticket` dan `GET /ws?ticket=` (BE §11.1; PRD 7.1, 9; Q-085, Q-087).

use application::realtime::ConnCtx;
use axum::Json;
use axum::extract::ws::WebSocketUpgrade;
use axum::extract::{FromRef, FromRequestParts, Query, State};
use axum::http::request::Parts;
use axum::response::Response;
use serde::{Deserialize, Serialize};
use shared::error::{AppError, DenyReason};
use utoipa::ToSchema;

use super::conn;
use super::hub::Hub;
use crate::auth::authenticator::{Authenticator, Principal, known_ip};
use crate::auth::client::Client;
use crate::auth::routes::tenant_of;
use crate::error::ApiError;
use crate::routing::{RouteTable, get, post};
use crate::tenancy::RequestContext;

/// Batas baca tungstenite. Frame di atas `FRAME_LIMIT` (4 KiB) tetap dibaca utuh agar koneksi
/// dapat ditutup dengan kode 1009 (Q-088); yang lebih besar dari batas ini memutus koneksi.
const READ_LIMIT: usize = 64 * 1024;

/// Dependensi rute realtime.
#[derive(Clone)]
pub struct WsState {
    hub: Hub,
    authenticator: Authenticator,
}

impl WsState {
    pub fn new(hub: Hub, authenticator: Authenticator) -> Self {
        Self { hub, authenticator }
    }
}

impl FromRef<WsState> for Authenticator {
    fn from_ref(state: &WsState) -> Self {
        state.authenticator.clone()
    }
}

/// Respons `POST /ws/ticket` (Q-087).
#[derive(Debug, Serialize, ToSchema)]
pub struct TicketResponse {
    /// 64 karakter hex, sekali pakai, berlaku 30 detik di host tenant penerbitnya.
    pub ticket: String,
}

/// Tiket untuk membuka `GET /ws?ticket=…` (BE §11.1, Q-087).
#[utoipa::path(
    post,
    path = "/api/v1/ws/ticket",
    tag = "realtime",
    security(("bearer" = [])),
    responses(
        (status = 200, description = "Tiket WebSocket sekali pakai.", body = TicketResponse),
        (status = "default", description = "Galat (BE §7.1): `token_expired`, `tenant_mismatch`, `session_revoked`, `forbidden` (sesi impersonasi).", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn issue_ticket(
    State(state): State<WsState>,
    principal: Principal,
) -> Result<Json<TicketResponse>, ApiError> {
    // Sesi impersonasi tidak membuka WebSocket (Q-105).
    if principal.impersonation.is_some() {
        return Err(AppError::Forbidden {
            reason: DenyReason::Forbidden,
            details: serde_json::Value::Null,
        }
        .into());
    }
    let ticket = state
        .hub
        .access()
        .issue(principal.tenant, principal.user, principal.session)
        .await?;
    Ok(Json(TicketResponse { ticket }))
}

#[derive(Deserialize)]
struct TicketQuery {
    #[serde(default)]
    ticket: String,
}

/// Konteks koneksi dari tiket, sebelum upgrade (Q-085): tiket tidak sah → 401
/// `ws_ticket_invalid`; sesi dicabut → 401 `session_revoked`.
struct Connection(ConnCtx);

impl FromRequestParts<WsState> for Connection {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &WsState) -> Result<Self, ApiError> {
        let ctx = parts
            .extensions
            .get::<RequestContext>()
            .copied()
            .ok_or_else(|| AppError::internal("resolve_tenant tidak terpasang"))?;
        let tenant = tenant_of(ctx)?;
        let ticket = Query::<TicketQuery>::try_from_uri(&parts.uri)
            .map(|Query(query)| query.ticket)
            .unwrap_or_default();
        let Ok(Client(client)) = Client::from_request_parts(parts, state).await;
        let ctx = state
            .hub
            .access()
            .open(tenant, &ticket, known_ip(client.ip))
            .await?;
        Ok(Self(ctx))
    }
}

async fn connect(
    Connection(ctx): Connection,
    State(state): State<WsState>,
    upgrade: WebSocketUpgrade,
) -> Response {
    upgrade
        .max_message_size(READ_LIMIT)
        .max_frame_size(READ_LIMIT)
        .on_upgrade(move |socket| conn::serve(state.hub, socket, ctx))
}

/// Rute realtime. Query string `/ws` tidak dicatat: `observe_http` hanya mencatat pola rute.
pub fn routes(state: WsState) -> RouteTable {
    RouteTable::new()
        .register(
            post("/api/v1/ws/ticket")
                .authenticated()
                .handler(issue_ticket),
        )
        // Tanpa access token: tiket sekali pakai menggantikannya (PRD 7.1) dan diperiksa extractor
        // `Connection` sebelum upgrade.
        .register(get("/ws").public().handler(connect))
        .with_state(state)
}
