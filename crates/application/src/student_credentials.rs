//! Password Kartu Login baru untuk satu atau banyak siswa (PRD AUTH-10, 9; Q-182) dengan
//! `credentials:reset`. Password lama langsung ditolak dan sesi siswa dicabut, kecuali siswa yang
//! sedang ujian. Password barunya tidak pernah keluar dari sini selain sebagai hash dan ciphertext;
//! membacanya lewat [`reveal`] dengan `credentials:decrypt` (Q-114). Kunci login tidak dibuka
//! (Q-181).

pub mod reveal;

use domain::audit::{Actor, AuditAction};
use domain::authz::catalog::perm;
use domain::student::StudentId;
use serde_json::json;
use shared::error::{AppError, ConflictCode, DenyReason};
use uuid::Uuid;

use crate::master::selected_ids;
use crate::ports::audit::AuditEntry;
use crate::ports::authz::{Action, Authorizer, Principal, Resource, Target, UserRef};
use crate::ports::job_runs::IdempotentRequest;
use crate::ports::proctoring::KickedSessions;
use crate::ports::student_credentials::{
    CardHolder, CardIssuer, NewCredentials, ResetDone, ResetOutcome, ResetSkip,
    StudentCredentialStore,
};
use crate::upload_job::request_hash;

/// Rute yang ikut di-hash bersama isinya (`request_hash`, ADR-0011).
const RESET_ROUTE: &str = "POST /api/v1/admin/students/credentials/reset";

/// `POST /admin/students/credentials/reset`.
#[derive(Clone)]
pub struct ResetCredentials<S, C, X, A> {
    store: S,
    cards: C,
    sessions: X,
    authorizer: A,
}

impl<S, C, X, A> ResetCredentials<S, C, X, A>
where
    S: StudentCredentialStore,
    C: CardIssuer,
    X: KickedSessions,
    A: Authorizer,
{
    pub fn new(store: S, cards: C, sessions: X, authorizer: A) -> Self {
        Self {
            store,
            cards,
            sessions,
            authorizer,
        }
    }

    pub async fn execute(
        &self,
        who: &Principal,
        key: Uuid,
        student_ids: &[String],
    ) -> Result<ResetDone, AppError> {
        let ids = selected_students(student_ids)?;
        let request = IdempotentRequest {
            key,
            user: who.user,
            route: RESET_ROUTE,
            request_hash: hash(&ids),
        };
        let found = self.store.find(who.tenant, &ids).await?;
        let mut allowed = Vec::new();
        let mut skipped = Vec::new();
        for &id in &ids {
            let Some(holder) = found.get(&id) else {
                skipped.push((id, ResetSkip::NotFound));
                continue;
            };
            if permitted(&self.authorizer, who, perm::CREDENTIALS_RESET, holder).await? {
                allowed.push(id);
            } else {
                skipped.push((id, ResetSkip::Forbidden));
            }
        }
        // Sebelum membuat password: hash argon2id mahal, dan kiriman ulang tidak memakainya.
        let outcome = match self.store.replay(who.tenant, &request).await? {
            Some(outcome) => outcome,
            None => {
                let new = self
                    .cards
                    .issue(who.tenant, &allowed)
                    .await?
                    .into_iter()
                    .map(|(student, sealed)| NewCredentials {
                        student,
                        sealed,
                        audit: audit(who, student),
                    })
                    .collect::<Vec<_>>();
                let release = |user| self.sessions.release(who.tenant, user);
                self.store
                    .reset(who.tenant, &request, &new, &skipped, release)
                    .await?
            }
        };
        match outcome {
            ResetOutcome::Done { done, ended } => {
                for (user, sessions) in ended {
                    self.sessions.ended(who.tenant, user, &sessions).await;
                }
                Ok(done)
            }
            ResetOutcome::Replayed(done) => Ok(done),
            ResetOutcome::KeyConflict => Err(AppError::Conflict {
                code: ConflictCode::IdempotencyConflict,
                details: json!({}),
            }),
        }
    }
}

fn selected_students(student_ids: &[String]) -> Result<Vec<StudentId>, AppError> {
    let ids = selected_ids("student_ids", student_ids)?;
    Ok(ids.into_iter().map(StudentId::from_uuid).collect())
}

/// Apakah pelaku berhak atas kartu `holder`. Alasan penolakan selain `forbidden` (tenant
/// ditangguhkan) berlaku untuk seluruh permintaan, sehingga menjadi galat.
async fn permitted(
    authorizer: &impl Authorizer,
    who: &Principal,
    action: Action,
    holder: &CardHolder,
) -> Result<bool, AppError> {
    let resource = Resource {
        tenant: who.tenant,
        target: Target::User(UserRef {
            id: holder.user,
            class_id: Some(holder.class.as_uuid()),
            exam: None,
        }),
    };
    match authorizer.authorize(who, action, &resource).await {
        Ok(()) => Ok(true),
        Err(AppError::Forbidden {
            reason: DenyReason::Forbidden,
            ..
        }) => Ok(false),
        Err(err) => Err(err),
    }
}

fn hash(ids: &[StudentId]) -> [u8; 32] {
    let ids: Vec<_> = ids.iter().map(ToString::to_string).collect();
    request_hash(RESET_ROUTE, json!(ids).to_string().as_bytes())
}

fn audit(who: &Principal, student: StudentId) -> AuditEntry {
    let mut entry = AuditEntry::new(
        Actor::User(who.user),
        AuditAction::CredentialsReset,
        Some(who.client_ip),
    );
    entry.resource_type = Some("student".to_owned());
    entry.resource_id = Some(student.to_string());
    entry
}

#[cfg(test)]
mod tests;
