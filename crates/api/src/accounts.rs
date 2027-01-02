//! F3-11.1: buka kunci login `/api/v1/admin/users/unlock` (PRD AUTH-02, 9; Q-181). Rute
//! dideklarasikan `.perm(accounts:unlock)` (BE §9.9); use case tetap memutuskan tiap akun lewat
//! `Authorizer`, termasuk `access:manage` untuk akun berperan terkunci.

use std::sync::Arc;

use application::accounts::{UnlockAccounts, Unlocked};
use application::ports::accounts::AccountStore;
use application::ports::authz::Authorizer;
use axum::Json;
use axum::extract::{FromRef, State};
use domain::authz::catalog::perm::ACCOUNTS_UNLOCK;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::auth::authenticator::{Authenticator, Principal};
use crate::auth::client::Client;
use crate::error::ApiError;
use crate::json::JsonBody;
use crate::routing::{RouteTable, post};

/// Dependensi rute buka kunci.
pub struct AccountState<S, A> {
    unlock: Arc<UnlockAccounts<S, A>>,
    authenticator: Authenticator,
}

impl<S, A> Clone for AccountState<S, A> {
    fn clone(&self) -> Self {
        Self {
            unlock: Arc::clone(&self.unlock),
            authenticator: self.authenticator.clone(),
        }
    }
}

impl<S, A> AccountState<S, A> {
    pub fn new(unlock: UnlockAccounts<S, A>, authenticator: Authenticator) -> Self {
        Self {
            unlock: Arc::new(unlock),
            authenticator,
        }
    }
}

impl<S, A> FromRef<AccountState<S, A>> for Authenticator {
    fn from_ref(state: &AccountState<S, A>) -> Self {
        state.authenticator.clone()
    }
}

/// Rute `/api/v1/admin/users`.
pub fn routes<S, A>(state: AccountState<S, A>) -> RouteTable
where
    S: AccountStore + 'static,
    A: Authorizer + 'static,
{
    RouteTable::new()
        .register(
            post("/api/v1/admin/users/unlock")
                .perm(ACCOUNTS_UNLOCK)
                .handler(unlock_accounts::<S, A>),
        )
        .with_state(state)
}

/// Akun yang dipilih.
#[derive(Debug, Default, Deserialize, ToSchema)]
#[serde(default)]
pub struct UnlockAccountsRequest {
    /// 1–200 ID akun login siswa atau staf (`user_id` siswa, `id` pengguna sistem); ID ganda
    /// dihitung sekali.
    #[schema(min_items = 1, max_items = 200)]
    pub user_ids: Vec<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SkippedAccount {
    /// ID akun.
    pub id: String,
    /// `not_found`, `forbidden` (akun Operator atau Admin Sekolah tanpa `access:manage`), atau
    /// `not_locked` (tidak sedang terkunci; hitungan percobaannya tidak diubah).
    pub reason: &'static str,
}

/// Keduanya urut ID.
#[derive(Debug, Serialize, ToSchema)]
pub struct UnlockAccountsResponse {
    pub processed: Vec<String>,
    pub skipped: Vec<SkippedAccount>,
}

impl From<Unlocked> for UnlockAccountsResponse {
    fn from(unlocked: Unlocked) -> Self {
        Self {
            processed: unlocked.processed.iter().map(ToString::to_string).collect(),
            skipped: unlocked
                .skipped
                .iter()
                .map(|(id, reason)| SkippedAccount {
                    id: id.to_string(),
                    reason: reason.as_str(),
                })
                .collect(),
        }
    }
}

/// Membuka kunci login akun yang 5 kali salah password (AUTH-02). Password tidak berubah.
#[utoipa::path(
    post,
    path = "/api/v1/admin/users/unlock",
    tag = "staff",
    security(("bearer" = [])),
    request_body = UnlockAccountsRequest,
    responses(
        (status = 200, description = "Tiap akun di `processed` langsung dapat login lagi; yang lain tercantum di `skipped` tanpa membatalkannya. Kiriman ulang aman: akun yang sudah terbuka dilewati.", body = UnlockAccountsResponse),
        (status = "default", description = "Galat (BE §7.1): `forbidden` tanpa `accounts:unlock`; `tenant_suspended`; `validation_failed` (`user_ids`: `required` atau `invalid`).", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn unlock_accounts<S, A>(
    State(state): State<AccountState<S, A>>,
    principal: Principal,
    Client(client): Client,
    JsonBody(body): JsonBody<UnlockAccountsRequest>,
) -> Result<Json<UnlockAccountsResponse>, ApiError>
where
    S: AccountStore,
    A: Authorizer,
{
    let who = principal.actor(client.ip);
    let unlocked = state.unlock.execute(&who, &body.user_ids).await?;
    Ok(Json(unlocked.into()))
}
