//! Siapa yang boleh mengikuti kanal ujian di gateway WebSocket (BE §11.3; Q-159 opsi a, ADR-0023).
//! Keanggotaan kanalnya sendiri ada di `api::ws`.

use domain::authz::catalog::perm;
use domain::exam::ExamId;
use serde_json::Value;
use shared::error::{AppError, DenyReason};
use time::OffsetDateTime;

use crate::exams;
use crate::ports::authz::Authorizer;
use crate::ports::exams::ExamStore;
use crate::ports::student_exams::StudentExamStore;
use crate::realtime::ConnCtx;
use crate::student_exams::exam_time;

/// Pemeriksaan kanal `exam:{eid}:staff` dan `exam:{eid}:students`.
pub struct ExamChannels<E, X, A> {
    exams: E,
    taken: X,
    authorizer: A,
}

impl<E, X, A> ExamChannels<E, X, A>
where
    E: ExamStore,
    X: StudentExamStore,
    A: Authorizer,
{
    pub fn new(exams: E, taken: X, authorizer: A) -> Self {
        Self {
            exams,
            taken,
            authorizer,
        }
    }

    /// `Ok(())` bila pemilik koneksi memegang `exams:monitor` pada ujian ini. Ujian yang tidak ada
    /// di tenant koneksi juga `forbidden`, agar keberadaannya tidak terungkap.
    pub async fn monitor(&self, ctx: &ConnCtx, exam: ExamId) -> Result<(), AppError> {
        let who = ctx.principal();
        let exam = self
            .exams
            .find(ctx.tenant, exam)
            .await?
            .ok_or(AppError::Forbidden {
                reason: DenyReason::Forbidden,
                details: Value::Null,
            })?;
        self.authorizer
            .authorize(&who, perm::EXAMS_MONITOR, &exams::resource(&who, &exam))
            .await
    }

    /// Ujian yang sudah dimulai pemilik koneksi dan masih menerima pengumpulan pada `now`, termasuk
    /// yang sudah dikumpulkan (*Buka Kembali*). Kosong untuk staf.
    pub async fn joined(
        &self,
        ctx: &ConnCtx,
        now: OffsetDateTime,
    ) -> Result<Vec<ExamId>, AppError> {
        let exams = self
            .taken
            .list(ctx.tenant, ctx.user)
            .await
            .map_err(AppError::internal)?;
        Ok(exams
            .iter()
            .filter(|exam| exam.started_at.is_some() && exam_time(exam).accepts_submit(now))
            .map(|exam| exam.id)
            .collect())
    }
}
