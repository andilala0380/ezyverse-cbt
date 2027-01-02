//! Password Kartu Login di `/api/v1/admin/students/credentials`: F3-11.2 `reset` membuat yang baru
//! (PRD AUTH-10, 9; Q-182) dan F3-06.3 `reveal` membuka yang tersimpan untuk dicetak (ADM-01; Q-183).
//! Rute dideklarasikan `.perm(…)` (BE §9.9); use case tetap memutuskan tiap siswa lewat
//! `Authorizer`. Hanya jawaban `reveal` yang memuat password, dan jawaban itu tidak disimpan cache.

use std::sync::Arc;

use application::ports::authz::Authorizer;
use application::ports::proctoring::KickedSessions;
use application::ports::student_credentials::{
    CardIssuer, CardVault, ResetDone, RevealDone, StudentCredentialStore,
};
use application::student_credentials::ResetCredentials;
use application::student_credentials::reveal::RevealCardPasswords;
use axum::Json;
use axum::extract::{FromRef, State};
use axum::http::header::CACHE_CONTROL;
use axum::http::{HeaderMap, HeaderName};
use domain::authz::catalog::perm::{CREDENTIALS_DECRYPT, CREDENTIALS_RESET};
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
    reveal: Arc<RevealCardPasswords<C, A>>,
    authenticator: Authenticator,
}

impl<S, C, X, A> Clone for StudentCredentialState<S, C, X, A> {
    fn clone(&self) -> Self {
        Self {
            reset: Arc::clone(&self.reset),
            reveal: Arc::clone(&self.reveal),
            authenticator: self.authenticator.clone(),
        }
    }
}

impl<S, C, X, A> StudentCredentialState<S, C, X, A> {
    pub fn new(
        reset: ResetCredentials<S, C, X, A>,
        reveal: RevealCardPasswords<C, A>,
        authenticator: Authenticator,
    ) -> Self {
        Self {
            reset: Arc::new(reset),
            reveal: Arc::new(reveal),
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
    C: CardIssuer + CardVault + 'static,
    X: KickedSessions + 'static,
    A: Authorizer + 'static,
{
    RouteTable::new()
        .register(
            post("/api/v1/admin/students/credentials/reset")
                .perm(CREDENTIALS_RESET)
                .handler(reset_student_credentials::<S, C, X, A>),
        )
        .register(
            post("/api/v1/admin/students/credentials/reveal")
                .perm(CREDENTIALS_DECRYPT)
                .handler(reveal_student_credentials::<S, C, X, A>),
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
    /// `not_found`, `forbidden` (misalnya kelasnya di luar cakupan peran pelaku), atau khusus
    /// `reveal`: `unreadable` (data terenkripsinya rusak, siswa perlu password baru).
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

/// Siswa yang password kartunya dibuka.
#[derive(Debug, Default, Deserialize, ToSchema)]
#[serde(default)]
pub struct RevealStudentCredentialsRequest {
    /// 1–200 ID siswa; ID ganda dihitung sekali.
    #[schema(min_items = 1, max_items = 200)]
    pub student_ids: Vec<String>,
}

/// Password Kartu Login seorang siswa.
// Sengaja tanpa `Debug`, agar password tidak dapat tercetak ke log.
#[derive(Serialize, ToSchema)]
pub struct RevealedCredential {
    pub student_id: String,
    pub password: String,
}

/// Semuanya urut ID.
#[derive(Serialize, ToSchema)]
pub struct RevealStudentCredentialsResponse {
    pub credentials: Vec<RevealedCredential>,
    pub skipped: Vec<SkippedStudent>,
}

impl From<RevealDone> for RevealStudentCredentialsResponse {
    fn from(done: RevealDone) -> Self {
        Self {
            credentials: done
                .credentials
                .iter()
                .map(|(id, password)| RevealedCredential {
                    student_id: id.to_string(),
                    password: password.expose().to_owned(),
                })
                .collect(),
            skipped: done
                .skipped
                .iter()
                .map(|(id, reason)| SkippedStudent {
                    id: id.to_string(),
                    reason: reason.as_str(),
                })
                .collect(),
        }
    }
}

/// Membuka password Kartu Login siswa untuk dicetak (ADM-01).
#[utoipa::path(
    post,
    path = "/api/v1/admin/students/credentials/reveal",
    tag = "master",
    security(("bearer" = [])),
    request_body = RevealStudentCredentialsRequest,
    responses(
        (status = 200, description = "Password siswa di `credentials`, dengan `Cache-Control: no-store`. Siswa di `skipped` tidak membatalkan yang lain. Setiap kelas yang passwordnya dibuka tercatat di audit log beserta jumlah siswanya, tanpa password.", body = RevealStudentCredentialsResponse,
            headers(("Cache-Control" = String, description = "`no-store`"))),
        (status = "default", description = "Galat (BE §7.1): `forbidden` tanpa `credentials:decrypt` atau saat impersonasi; `tenant_suspended`; `validation_failed` (`student_ids`: `required` atau `invalid`).", body = crate::openapi::ErrorEnvelope),
    )
)]
pub async fn reveal_student_credentials<S, C, X, A>(
    State(state): State<StudentCredentialState<S, C, X, A>>,
    principal: Principal,
    Client(client): Client,
    JsonBody(body): JsonBody<RevealStudentCredentialsRequest>,
) -> Result<
    (
        [(HeaderName, &'static str); 1],
        Json<RevealStudentCredentialsResponse>,
    ),
    ApiError,
>
where
    C: CardVault,
    A: Authorizer,
{
    let who = principal.actor(client.ip);
    let done = state.reveal.execute(&who, &body.student_ids).await?;
    Ok(([(CACHE_CONTROL, "no-store")], Json(done.into())))
}
