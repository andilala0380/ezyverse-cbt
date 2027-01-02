//! Password Kartu Login baru (PRD AUTH-10; Q-182) lewat [`TenantTx`]: hash login dan ciphertext,
//! sesi, perangkat, audit, dan kunci idempoten dalam satu transaksi.

use std::collections::HashMap;

use application::ports::job_runs::{IdempotentRequest, Replay};
use application::ports::student_credentials::{
    CardHolder, NewCredentials, ResetDone, ResetOutcome, ResetSkip, StudentCredentialStore,
};
use application::ports::students::StudentPortError;
use domain::identity::UserId;
use domain::master::ClassId;
use domain::participant::ParticipantStatus;
use domain::student::StudentId;
use domain::tenant::TenantId;
use serde_json::{Value, json};
use shared::error::AppError;
use sqlx::PgPool;
use uuid::Uuid;

use super::audit::insert_audit_entry;
use super::devices::{login_exam, release_device};
use super::identity::revoke_all;
use super::{PgTenantUnitOfWork, TenantTx, idempotency};

fn port(err: impl Into<Box<dyn std::error::Error + Send + Sync>>) -> StudentPortError {
    StudentPortError::new(err)
}

/// [`StudentCredentialStore`] di atas `users`, `students`, dan `sessions`.
#[derive(Clone)]
pub struct PgStudentCredentials {
    uow: PgTenantUnitOfWork,
}

impl PgStudentCredentials {
    /// Pool harus terhubung sebagai `ezcbt_app`.
    pub fn new(pool: PgPool) -> Self {
        Self {
            uow: PgTenantUnitOfWork::new(pool),
        }
    }
}

/// Hasil untuk `idempotency_keys.response`.
fn done_json(done: &ResetDone) -> Value {
    let texts = |ids: &[StudentId]| ids.iter().map(ToString::to_string).collect::<Vec<_>>();
    json!({
        "processed": texts(&done.processed),
        "skipped": done
            .skipped
            .iter()
            .map(|(id, reason)| json!({ "id": id.to_string(), "reason": reason.as_str() }))
            .collect::<Vec<_>>(),
        "sessions_kept": texts(&done.sessions_kept),
    })
}

fn stored_done(response: &Value) -> Result<ResetDone, StudentPortError> {
    let broken = || port("jawaban idempoten password siswa rusak");
    let id = |value: &Value| {
        value
            .as_str()
            .and_then(|text| Uuid::parse_str(text).ok())
            .map(StudentId::from_uuid)
            .ok_or_else(broken)
    };
    let list = |key: &str| response[key].as_array().ok_or_else(broken);
    let ids = |key: &str| list(key)?.iter().map(id).collect::<Result<Vec<_>, _>>();
    Ok(ResetDone {
        processed: ids("processed")?,
        skipped: list("skipped")?
            .iter()
            .map(|entry| {
                let reason = entry["reason"].as_str().and_then(ResetSkip::parse);
                Ok((id(&entry["id"])?, reason.ok_or_else(broken)?))
            })
            .collect::<Result<_, StudentPortError>>()?,
        sessions_kept: ids("sessions_kept")?,
    })
}

async fn replayed(
    tx: &mut TenantTx<'_>,
    request: &IdempotentRequest,
) -> Result<Option<ResetOutcome>, StudentPortError> {
    Ok(
        match idempotency::replay(tx, request).await.map_err(port)? {
            Replay::Fresh => None,
            Replay::Same(response) => Some(ResetOutcome::Replayed(stored_done(&response)?)),
            Replay::Conflict => Some(ResetOutcome::KeyConflict),
        },
    )
}

/// Akun siswa yang belum dihapus, terkunci sampai transaksi selesai: login dan penggantian lain
/// atas akun yang sama menunggu. Urut ID akun, seperti buka kunci massal, agar tidak saling kunci.
async fn lock_students(
    tx: &mut TenantTx<'_>,
    students: &[Uuid],
) -> Result<HashMap<StudentId, UserId>, sqlx::Error> {
    let rows = sqlx::query!(
        "SELECT s.id, s.user_id FROM students s
           JOIN users u ON u.tenant_id = s.tenant_id AND u.id = s.user_id
          WHERE s.tenant_id = $1 AND s.id = ANY($2) AND s.deleted_at IS NULL
          ORDER BY u.id
            FOR NO KEY UPDATE OF s, u",
        tx.tenant_id().as_uuid(),
        students
    )
    .fetch_all(tx.conn())
    .await?;
    Ok(rows
        .into_iter()
        .map(|row| (StudentId::from_uuid(row.id), UserId::from_uuid(row.user_id)))
        .collect())
}

/// Siswa di antara `students` yang punya sesi aktif, beserta apakah pesertanya ada yang berstatus
/// berlangsung atau diblokir.
async fn signed_in(
    tx: &mut TenantTx<'_>,
    students: &[Uuid],
) -> Result<Vec<(StudentId, bool)>, sqlx::Error> {
    let running = [ParticipantStatus::Berlangsung, ParticipantStatus::Diblokir]
        .map(|status| status.as_str().to_owned());
    let rows = sqlx::query!(
        r#"SELECT s.id,
                  EXISTS (SELECT 1 FROM exam_participants p
                           WHERE p.tenant_id = s.tenant_id AND p.student_id = s.id
                             AND p.status = ANY($3)) AS "running!"
             FROM students s
            WHERE s.tenant_id = $1 AND s.id = ANY($2)
              AND EXISTS (SELECT 1 FROM sessions x
                           WHERE x.tenant_id = s.tenant_id AND x.user_id = s.user_id
                             AND x.revoked_at IS NULL AND x.expires_at > now())
            ORDER BY s.id"#,
        tx.tenant_id().as_uuid(),
        students,
        &running
    )
    .fetch_all(tx.conn())
    .await?;
    Ok(rows
        .into_iter()
        .map(|row| (StudentId::from_uuid(row.id), row.running))
        .collect())
}

async fn replace_passwords(
    tx: &mut TenantTx<'_>,
    new: &[(UserId, &NewCredentials)],
) -> Result<(), StudentPortError> {
    let tenant = tx.tenant_id().as_uuid();
    let users: Vec<_> = new.iter().map(|(user, _)| user.as_uuid()).collect();
    let hashes: Vec<_> = new
        .iter()
        .map(|(_, new)| new.sealed.password_hash.clone())
        .collect();
    let students: Vec<_> = new.iter().map(|(_, new)| new.student.as_uuid()).collect();
    let sealed: Vec<_> = new
        .iter()
        .map(|(_, new)| new.sealed.card_password_enc.clone())
        .collect();
    let accounts = sqlx::query!(
        "UPDATE users u SET password_hash = n.hash, updated_at = now()
           FROM unnest($2::uuid[], $3::text[]) AS n(id, hash)
          WHERE u.tenant_id = $1 AND u.id = n.id",
        tenant,
        &users,
        &hashes
    )
    .execute(tx.conn())
    .await
    .map_err(port)?;
    let cards = sqlx::query!(
        "UPDATE students s SET card_password_enc = n.sealed, updated_at = now()
           FROM unnest($2::uuid[], $3::bytea[]) AS n(id, sealed)
          WHERE s.tenant_id = $1 AND s.id = n.id",
        tenant,
        &students,
        &sealed
    )
    .execute(tx.conn())
    .await
    .map_err(port)?;
    let all = u64::try_from(new.len()).map_err(port)?;
    if accounts.rows_affected() != all || cards.rows_affected() != all {
        return Err(port("siswa berubah selama dikunci"));
    }
    Ok(())
}

impl StudentCredentialStore for PgStudentCredentials {
    async fn find(
        &self,
        tenant: TenantId,
        ids: &[StudentId],
    ) -> Result<HashMap<StudentId, CardHolder>, StudentPortError> {
        let ids: Vec<_> = ids.iter().map(StudentId::as_uuid).collect();
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        let rows = sqlx::query!(
            "SELECT id, user_id, class_id FROM students
              WHERE tenant_id = $1 AND id = ANY($2) AND deleted_at IS NULL",
            tenant.as_uuid(),
            &ids
        )
        .fetch_all(tx.conn())
        .await
        .map_err(port)?;
        tx.commit().await.map_err(port)?;
        Ok(rows
            .into_iter()
            .map(|row| {
                let holder = CardHolder {
                    user: UserId::from_uuid(row.user_id),
                    class: ClassId::from_uuid(row.class_id),
                };
                (StudentId::from_uuid(row.id), holder)
            })
            .collect())
    }

    async fn replay(
        &self,
        tenant: TenantId,
        request: &IdempotentRequest,
    ) -> Result<Option<ResetOutcome>, StudentPortError> {
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        let outcome = replayed(&mut tx, request).await?;
        tx.commit().await.map_err(port)?;
        Ok(outcome)
    }

    async fn reset<F, Fut>(
        &self,
        tenant: TenantId,
        request: &IdempotentRequest,
        new: &[NewCredentials],
        skipped: &[(StudentId, ResetSkip)],
        release: F,
    ) -> Result<ResetOutcome, AppError>
    where
        F: Fn(UserId) -> Fut + Send + Sync,
        Fut: Future<Output = Result<(), AppError>> + Send,
    {
        let students: Vec<_> = new.iter().map(|new| new.student.as_uuid()).collect();
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        let users = lock_students(&mut tx, &students).await.map_err(port)?;
        // Dibaca sesudah penguncian: kiriman kembar yang bersamaan melihat jawaban yang pertama.
        if let Some(outcome) = replayed(&mut tx, request).await? {
            return Ok(outcome);
        }

        let mut done = ResetDone {
            skipped: skipped.to_vec(),
            ..ResetDone::default()
        };
        let mut replaced = Vec::with_capacity(new.len());
        for new in new {
            match users.get(&new.student) {
                Some(user) => {
                    done.processed.push(new.student);
                    replaced.push((*user, new));
                }
                None => done.skipped.push((new.student, ResetSkip::NotFound)),
            }
        }
        done.processed.sort();
        done.skipped.sort_by_key(|(id, _)| *id);

        replace_passwords(&mut tx, &replaced).await?;
        for (_, new) in &replaced {
            insert_audit_entry(&mut tx, &new.audit)
                .await
                .map_err(port)?;
        }

        let mut ended = Vec::new();
        for (student, running) in signed_in(&mut tx, &students).await.map_err(port)? {
            // Peserta yang waktunya sudah habis tidak lagi "sedang ujian" (AUTH-04).
            let in_exam = running
                && login_exam(&mut tx, student)
                    .await?
                    .is_some_and(|exam| exam.in_progress);
            if in_exam {
                done.sessions_kept.push(student);
                continue;
            }
            let Some(&user) = users.get(&student) else {
                continue;
            };
            let revoked = revoke_all(&mut tx, user).await.map_err(port)?;
            release_device(&mut tx, user).await?;
            ended.push((user, revoked));
        }

        if !idempotency::claim(&mut tx, request, &done_json(&done))
            .await
            .map_err(port)?
        {
            // Kunci yang sama baru saja dipakai kiriman lain; transaksi ini dibatalkan.
            return Ok(replayed(&mut tx, request)
                .await?
                .unwrap_or(ResetOutcome::KeyConflict));
        }
        // Terakhir sebelum commit: setelah ini hanya commit yang masih bisa gagal.
        for (user, _) in &ended {
            release(*user).await?;
        }
        tx.commit().await.map_err(port)?;
        Ok(ResetOutcome::Done { done, ended })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hasil_tersimpan_terbaca_kembali() {
        let id = |n| StudentId::from_uuid(Uuid::from_u128(n));
        let done = ResetDone {
            processed: vec![id(1), id(2)],
            skipped: vec![(id(3), ResetSkip::Forbidden), (id(4), ResetSkip::NotFound)],
            sessions_kept: vec![id(2)],
        };
        assert_eq!(stored_done(&done_json(&done)).expect("terbaca"), done);
        for broken in [
            json!({}),
            json!({ "processed": ["x"], "skipped": [], "sessions_kept": [] }),
            json!({
                "processed": [],
                "skipped": [{ "id": id(1).to_string(), "reason": "lain" }],
                "sessions_kept": [],
            }),
        ] {
            assert!(stored_done(&broken).is_err(), "{broken}");
        }
    }
}
