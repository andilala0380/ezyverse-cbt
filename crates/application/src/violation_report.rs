//! Laporan Pelanggaran satu ujian (PRD AUD-01; Q-175 opsi a).
//!
//! - **Izin** `violations:view` pada ujiannya, atau pada sesi atau ruangnya (ADR-0036).
//! - **Satu linimasa** untuk enam jenis kejadian, terlama lebih dulu; cursor berisi waktu server dan
//!   ID, sehingga urutannya tetap lintas jenis.
//! - Pembacanya termasuk Guru, sehingga alamat IP perangkat tidak ikut.

pub mod export;

use domain::authz::catalog::perm;
use domain::exam::ExamId;
use domain::master::ClassId;
use domain::student::StudentId;
use domain::violation_report::{TimelineKind, ViolationReportError};
use serde::{Deserialize, Serialize};
use shared::error::AppError;
use shared::pagination::{Page, decode_cursor, page_limit};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::exams;
use crate::master::Fields;
use crate::master::students::given;
use crate::ports::authz::{Authorizer, Principal};
use crate::ports::exams::ExamStore;
use crate::ports::violation_report::{
    TimelineEntry, TimelineKey, TimelineQuery, ViolationReportPortError, ViolationReportStore,
};

impl From<ViolationReportPortError> for AppError {
    fn from(err: ViolationReportPortError) -> Self {
        AppError::internal(err)
    }
}

/// Saringan linimasa, belum divalidasi.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TimelineInput {
    /// Satu jenis atau lebih, dipisah koma.
    pub kind: Option<String>,
    pub class_id: Option<String>,
    pub student_id: Option<String>,
    pub cursor: Option<String>,
    pub limit: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
struct TimelineCursor {
    at: i128,
    id: u128,
}

impl TimelineCursor {
    fn of(entry: &TimelineEntry) -> Self {
        Self {
            at: entry.at.unix_timestamp_nanos(),
            id: entry.id.as_u128(),
        }
    }

    fn key(self) -> Option<TimelineKey> {
        Some(TimelineKey {
            at: OffsetDateTime::from_unix_timestamp_nanos(self.at).ok()?,
            id: Uuid::from_u128(self.id),
        })
    }
}

fn kinds(text: &str) -> Result<Vec<TimelineKind>, ViolationReportError> {
    text.split(',')
        .map(|kind| TimelineKind::parse(kind.trim()))
        .collect()
}

/// Saringan yang tervalidasi dan `limit` halamannya.
fn query(input: &TimelineInput) -> Result<(TimelineQuery, u32), AppError> {
    let mut fields = Fields::default();
    let kinds = given(input.kind.as_deref()).map(kinds);
    if matches!(kinds, Some(Err(_))) {
        fields.push("kind", "invalid");
    }
    let class = given(input.class_id.as_deref()).map(Uuid::parse_str);
    if matches!(class, Some(Err(_))) {
        fields.push("class_id", "invalid");
    }
    let student = given(input.student_id.as_deref()).map(Uuid::parse_str);
    if matches!(student, Some(Err(_))) {
        fields.push("student_id", "invalid");
    }
    let after = input
        .cursor
        .as_deref()
        .map(|cursor| decode_cursor::<TimelineCursor>(cursor).and_then(TimelineCursor::key));
    if after == Some(None) {
        fields.push("cursor", "invalid");
    }
    let limit = page_limit(input.limit);
    if limit.is_none() {
        fields.push("limit", "invalid");
    }
    fields.finish()?;
    let limit = limit.ok_or_else(|| AppError::internal("limit tidak ada setelah validasi"))?;
    let query = TimelineQuery {
        kinds: kinds
            .and_then(Result::ok)
            .unwrap_or_else(|| TimelineKind::ALL.to_vec()),
        class: class.and_then(Result::ok).map(ClassId::from_uuid),
        student: student.and_then(Result::ok).map(StudentId::from_uuid),
        after: after.flatten(),
        fetch: limit.saturating_add(1),
    };
    Ok((query, limit))
}

/// Laporan Pelanggaran bagi staf.
#[derive(Clone)]
pub struct ReadViolationReport<E, R, A> {
    exams: E,
    report: R,
    authorizer: A,
}

impl<E, R, A> ReadViolationReport<E, R, A>
where
    E: ExamStore,
    R: ViolationReportStore,
    A: Authorizer,
{
    pub fn new(exams: E, report: R, authorizer: A) -> Self {
        Self {
            exams,
            report,
            authorizer,
        }
    }

    /// Satu halaman linimasa `exam`, terlama lebih dulu.
    pub async fn timeline(
        &self,
        who: &Principal,
        exam: ExamId,
        input: TimelineInput,
    ) -> Result<Page<TimelineEntry>, AppError> {
        let found = self
            .exams
            .find(who.tenant, exam)
            .await?
            .ok_or_else(|| AppError::not_found(exams::ENTITY))?;
        let coverage = self
            .authorizer
            .exam_coverage(who, perm::VIOLATIONS_VIEW, &exams::exam_ref(&found))
            .await?;
        let (query, limit) = query(&input)?;
        let rows = self
            .report
            .timeline(who.tenant, exam, &coverage, &query)
            .await?;
        Ok(Page::from_rows(rows, limit, TimelineCursor::of))
    }
}

#[cfg(test)]
mod tests {
    use shared::error::ErrorCode;
    use shared::pagination::encode_cursor;

    use super::*;

    fn some(text: &str) -> Option<String> {
        Some(text.to_owned())
    }

    #[test]
    fn tanpa_saringan_berisi_keenam_jenis() {
        let (query, limit) = query(&TimelineInput {
            kind: some("  "),
            ..TimelineInput::default()
        })
        .expect("sah");
        assert_eq!(query.kinds, TimelineKind::ALL);
        assert_eq!(
            (query.class, query.student, query.after),
            (None, None, None)
        );
        assert_eq!((limit, query.fetch), (50, 51));
    }

    #[test]
    fn saringan_dan_cursor_terbaca() {
        let (class, student, id) = (Uuid::from_u128(1), Uuid::from_u128(2), Uuid::from_u128(3));
        let at = OffsetDateTime::from_unix_timestamp_nanos(1_798_700_000_123_456_000).expect("at");
        let (query, limit) = query(&TimelineInput {
            kind: some("warning, violation"),
            class_id: Some(class.to_string()),
            student_id: Some(student.to_string()),
            cursor: Some(encode_cursor(&TimelineCursor {
                at: at.unix_timestamp_nanos(),
                id: id.as_u128(),
            })),
            limit: Some(2),
        })
        .expect("sah");
        assert_eq!(
            query,
            TimelineQuery {
                kinds: vec![TimelineKind::Warning, TimelineKind::Violation],
                class: Some(ClassId::from_uuid(class)),
                student: Some(StudentId::from_uuid(student)),
                after: Some(TimelineKey { at, id }),
                fetch: 3,
            }
        );
        assert_eq!(limit, 2);
    }

    #[test]
    fn saringan_rusak_ditolak_per_kolom() {
        let err = query(&TimelineInput {
            kind: some("violation,"),
            class_id: some("x"),
            student_id: some("x"),
            cursor: some("zz"),
            limit: Some(0),
        })
        .expect_err("rusak");
        assert_eq!(err.code(), ErrorCode::ValidationFailed);
        let fields: Vec<_> = err.public_details()["fields"]
            .as_array()
            .expect("fields")
            .iter()
            .map(|field| field["field"].as_str().unwrap_or_default().to_owned())
            .collect();
        assert_eq!(
            fields,
            ["kind", "class_id", "student_id", "cursor", "limit"]
        );
    }
}
