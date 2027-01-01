//! Siapa yang boleh mengikuti kanal ujian di gateway WebSocket, dan kejadian siswa mana yang boleh
//! diterimanya (BE §11.3; Q-159 opsi a, ADR-0023; Q-179 opsi a, ADR-0036).
//! Keanggotaan kanalnya sendiri ada di `api::ws`.

use std::collections::HashSet;
use std::sync::Arc;

use domain::authz::catalog::perm;
use domain::authz::exam_coverage::ExamCoverage;
use domain::exam::ExamId;
use domain::student::StudentId;
use domain::tenant::TenantId;
use serde_json::Value;
use shared::error::{AppError, DenyReason};
use time::OffsetDateTime;

use crate::exams;
use crate::ports::authz::Authorizer;
use crate::ports::exams::ExamStore;
use crate::ports::monitoring::AssignedStudents;
use crate::ports::student_exams::StudentExamStore;
use crate::realtime::ConnCtx;
use crate::student_exams::exam_time;

/// Siswa yang kejadiannya boleh diterima satu koneksi staf.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WatchedStudents {
    All,
    Only(Arc<HashSet<StudentId>>),
}

/// Pemeriksaan kanal `exam:{eid}:staff`, `exam:{eid}:students`, dan kejadian siswa di kanal `staff`.
pub struct ExamChannels<E, X, M, A> {
    exams: E,
    taken: X,
    students: M,
    authorizer: A,
}

impl<E, X, M, A> ExamChannels<E, X, M, A>
where
    E: ExamStore,
    X: StudentExamStore,
    M: AssignedStudents,
    A: Authorizer,
{
    pub fn new(exams: E, taken: X, students: M, authorizer: A) -> Self {
        Self {
            exams,
            taken,
            students,
            authorizer,
        }
    }

    async fn watched(
        &self,
        tenant: TenantId,
        coverage: ExamCoverage,
    ) -> Result<WatchedStudents, AppError> {
        if coverage.is_whole() {
            return Ok(WatchedStudents::All);
        }
        let students = self
            .students
            .students(tenant, &coverage.session_slots(), &coverage.rooms())
            .await?;
        Ok(WatchedStudents::Only(Arc::new(students)))
    }

    /// Siswa `exam` yang dicakup `exams:monitor` pemilik koneksi, atau `forbidden`. Ujian yang tidak
    /// ada di tenant koneksi juga `forbidden`, agar keberadaannya tidak terungkap.
    pub async fn monitor(&self, ctx: &ConnCtx, exam: ExamId) -> Result<WatchedStudents, AppError> {
        let who = ctx.principal();
        let exam = self
            .exams
            .find(ctx.tenant, exam)
            .await?
            .ok_or(AppError::Forbidden {
                reason: DenyReason::Forbidden,
                details: Value::Null,
            })?;
        let coverage = self
            .authorizer
            .exam_coverage(&who, perm::EXAMS_MONITOR, &exams::exam_ref(&exam))
            .await?;
        self.watched(ctx.tenant, coverage).await
    }

    /// Cakupan yang sama tanpa log keputusan, untuk menyaring event; `None` bila ditolak. Tanpa
    /// `exam`: siswa yang tidak punya ujian hari itu.
    pub async fn supervised(
        &self,
        ctx: &ConnCtx,
        exam: Option<ExamId>,
    ) -> Result<Option<WatchedStudents>, AppError> {
        let who = ctx.principal();
        let mut asked = Vec::new();
        if let Some(id) = exam {
            let Some(found) = self.exams.find(ctx.tenant, id).await? else {
                return Ok(None);
            };
            asked.push(exams::exam_ref(&found));
        }
        let mut supervision = self
            .authorizer
            .supervision(&who, perm::EXAMS_MONITOR, &asked)
            .await?;
        if exam.is_none() {
            return Ok(supervision.school.then_some(WatchedStudents::All));
        }
        match supervision.exams.pop().flatten() {
            Some(coverage) => self.watched(ctx.tenant, coverage).await.map(Some),
            None => Ok(None),
        }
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
