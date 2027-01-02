//! F3-11.2: password Kartu Login baru `/api/v1/admin/students/credentials/reset` (PRD AUTH-10, 9;
//! Q-182). Rute dideklarasikan `.perm(credentials:reset)` (BE §9.9); use case tetap memutuskan tiap
//! siswa lewat `Authorizer`. Jawabannya tidak pernah memuat password.

use std::sync::Arc;

use application::ports::authz::Authorizer;
use application::ports::proctoring::KickedSessions;
use application::ports::student_credentials::{CardIssuer, ResetDone, StudentCredentialStore};
use application::student_credentials::ResetCredentials;
use axum::Json;
use axum::extract::{FromRef, State};
use axum::http::HeaderMap;
use domain::authz::catalog::perm::CREDENTIALS_RESET;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::auth::authenticator::{Authenticator, Principal};
use crate::auth::client::Client;
use crate::error::ApiError;
use crate::json::JsonBody;
use crate::routing::{RouteTable, post};
use crate::student_import::idempotency_key;

/// Dependensi rute password siswa.
pub struct StudentCredentialState<S, C, X, A> {
    reset: Arc<ResetCredentials<S, C, X, A>>,
    authenticator: Authenticator,
}

impl<S, C, X, A> Clone for StudentCredentialState<S, C, X, A> {
    fn clone(&self) -> Self {
        Self {
            reset: Arc::clone(&self.reset),
            authenticator: self.authenticator.clone(),
        }
    }
}

impl<S, C, X, A> StudentCredentialState<S, C, X, A> {
    pub fn new(reset: ResetCredentials<S, C, X, A>, authenticator: Authenticator) -> Self {
        Self {
            reset: Arc::new(reset),
            authenticator,
        }
    }
}

impl<S, C, X, A> FromRef<StudentCredentialState<S, C, X, A>> for Authenticator {
    fn from_ref(state: &StudentCredentialState<S, C, X, A>) -> Self {
        state.authenticator.clone()
    }
}

/// Rute `/api/v1/admin/students/credentials`.
pub fn routes<S, C, X, A>(state: StudentCredentialState<S, C, X, A>) -> RouteTable
where
    S: StudentCredentialStore + 'static,
    C: CardIssuer + 'static,
    X: KickedSessions + 'static,
    A: Authorizer + 'static,
{
    RouteTable::new()
        .register(
            post("/api/v1/admin/students/credentials/reset")
                .perm(CREDENTIALS_RESET)
                .handler(reset_student_credentials::<S, C, X, A>),
        )
        .with_state(state)
}

/// Siswa yang dipilih.
#[derive(Debug, Default, Deserialize, ToSchema)]
#[serde(default)]
pub struct ResetStudentCredentialsRequest {
    /// 1–200 ID siswa; ID ganda dihitung sekali.
    #[schema(min_items = 1, max_items = 200)]
    pub student_ids: Vec<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SkippedStudent {
    /// ID siswa.
    pub id: String,
    /// `not_found` atau `forbidden` (misalnya kelasnya di luar cakupan peran pelaku).
    pub reason: &'static str,
}

/// Semuanya urut ID.
#[derive(Debug, Serialize, ToSchema)]
pub struct ResetStudentCredentialsResponse {
    pub processed: Vec<String>,
    pub skipped: Vec<SkippedStudent>,
    /// Bagian dari `processed` yang tidak dikeluarkan karena sedang mengerjakan ujian. Password
    /// barunya berlaku pada login berikutnya.
    pub sessions_kept: Vec<String>,
}

impl From<ResetDone> for ResetStudentCredentialsResponse {
    fn from(done: ResetDone) -> Self {
        Self {
            processed: done.processed.iter().map(ToString::to_string).collect(),
            skipped: done
                .skipped
                .iter()
                .map(|(id, reason)| SkippedStudent {
                    id: id.to_string(),
                    reason: reason.as_str(),
                })
                .collect(),
            sessions_kept: done.sessions_kept.iter().map(ToString::to_string).collect(),
        }
    }
}

/// Mengganti password Kartu Login siswa dengan password acak (AUTH-10).
#[utoipa::path(
    post,
    path = "/api/v1/admin/students/credentials/reset",
    tag = "master",
    security(("bearer" = [])),
    params(
        ("Idempotency-Key" = String, Header, description = "UUID dari klien, mis. `0193a000-0000-7000-8000-000000000001`. Kunci dan isi yang sama dalam 24 jam mengembalikan hasil pertama tanpa mengganti password lagi."),
    ),
    request_body = ResetStudentCredentialsRequest,
    responses(
        (status = 200, description = "Password lama siswa di `processed` langsung ditolak dan sesinya dicabut, kecuali yang tercantum di `sessions_kept`. Password barunya tidak ada di jawaban; melihatnya butuh `credentials:decrypt`. Siswa di `skipped` tidak berubah dan tidak membatalkan yang lain. Kunci login karena salah password (AUTH-02) tidak dibuka.", body = ResetStudentCredentialsResponse),
        (status = "default", description = "Galat (BE §7.1): `forbidden` tanpa `credentials:reset`; `tenant_suspended`; `validation_failed` (`student_ids`, `Idempotency-Key`: `required` atau `invalid`); `idempotency_conflict` bila kunci sudah dipakai untuk isi lain.", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn reset_student_credentials<S, C, X, A>(
    State(state): State<StudentCredentialState<S, C, X, A>>,
    principal: Principal,
    Client(client): Client,
    headers: HeaderMap,
    JsonBody(body): JsonBody<ResetStudentCredentialsRequest>,
) -> Result<Json<ResetStudentCredentialsResponse>, ApiError>
where
    S: StudentCredentialStore,
    C: CardIssuer,
    X: KickedSessions,
    A: Authorizer,
{
    let key = idempotency_key(&headers)?;
    let who = principal.actor(client.ip);
    let done = state.reset.execute(&who, key, &body.student_ids).await?;
    Ok(Json(done.into()))
}
