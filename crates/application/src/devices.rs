//! Keputusan pengawas atas permintaan perangkat siswa dan *Keluarkan sesi lama* (PRD PRC-09,
//! PRC-12, AUTH-04..07; Q-158 opsi a, ADR-0022).
//!
//! - **Izin:** `devices:decide` diperiksa pada ujian, untuk melihat daftar maupun memutuskan;
//!   `students:end_session` pada akun siswanya, dengan ujiannya saat itu sebagai cakupan penugasan
//!   (ADR-0034).
//! - **Setujui massal** melewati permintaan yang menunggu lebih dari 15 menit; satu permintaan yang
//!   dikirim sendirian tetap bisa disetujui. Menolak tidak melewatinya.
//! - **Keputusan bersamaan:** baris permintaan dikunci, sehingga hanya satu pengawas yang
//!   memutuskan; yang lain mendapat `not_pending`.
//! - Siswa tidak dikirimi event: halaman loginnya mencoba ulang tiap 5 detik (AUTH-06).

use std::collections::HashSet;

use domain::audit::{Actor, AuditAction};
use domain::authz::catalog::perm;
use domain::authz::exam_coverage::ExamCoverage;
use domain::device::{DeviceRequestId, DeviceRequestStatus, REJECT_REASON_MAX_CHARS};
use domain::exam::ExamId;
use domain::student::StudentId;
use serde::{Deserialize, Serialize};
use serde_json::json;
use shared::error::{AppError, ConflictCode};
use shared::pagination::{MAX_LIMIT, Page, decode_cursor, page_limit};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::exams;
use crate::master::Fields;
use crate::ports::audit::AuditEntry;
use crate::ports::authz::{Authorizer, Principal, Resource, Target, UserRef};
use crate::ports::devices::{
    DecideOutcome, Decided, Decision, DevicePortError, DeviceRequestKey, DeviceRequestQuery,
    DeviceRequestRow, DeviceRequestStore,
};
use crate::ports::exams::ExamStore;
use crate::ports::job_runs::IdempotentRequest;
use crate::ports::realtime::{Event, EventPublisher, StaffAudience};
use crate::ports::students::StudentSessions;
use crate::upload_job::request_hash;

/// Rute keputusan yang ikut di-hash bersama isinya (`request_hash`, ADR-0011).
const DECIDE_ROUTE: &str = "POST /api/v1/admin/exams/{id}/device-requests/decide";

impl From<DevicePortError> for AppError {
    fn from(err: DevicePortError) -> Self {
        AppError::internal(err)
    }
}

/// Saringan daftar permintaan, belum divalidasi.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ListDeviceRequestsInput {
    pub cursor: Option<String>,
    pub limit: Option<u32>,
}

/// Body keputusan, belum divalidasi.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DecideInput {
    pub request_ids: Vec<String>,
    pub approve: Option<bool>,
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
struct DeviceRequestCursor {
    decided: bool,
    requested_at: i128,
    id: u128,
}

impl DeviceRequestCursor {
    fn of(row: &DeviceRequestRow) -> Self {
        Self {
            decided: row.status != DeviceRequestStatus::Pending,
            requested_at: row.requested_at.unix_timestamp_nanos(),
            id: row.id.as_uuid().as_u128(),
        }
    }

    fn key(self) -> Option<DeviceRequestKey> {
        Some(DeviceRequestKey {
            decided: self.decided,
            requested_at: OffsetDateTime::from_unix_timestamp_nanos(self.requested_at).ok()?,
            id: DeviceRequestId::from_uuid(Uuid::from_u128(self.id)),
        })
    }
}

/// Body yang tervalidasi: ID tanpa ganda, urut seperti yang dikirim.
fn decision(exam: ExamId, input: &DecideInput) -> Result<Decision, AppError> {
    let mut fields = Fields::default();
    let mut seen = HashSet::new();
    let requests: Option<Vec<_>> = input
        .request_ids
        .iter()
        .map(|text| Uuid::parse_str(text.trim()).ok())
        .collect::<Option<Vec<_>>>()
        .map(|ids| {
            ids.into_iter()
                .filter(|id| seen.insert(*id))
                .map(DeviceRequestId::from_uuid)
                .collect()
        });
    // Satu halaman daftar adalah pilihan terbanyak yang mungkin.
    let most = usize::try_from(MAX_LIMIT).unwrap_or(usize::MAX);
    match &requests {
        Some(ids) if ids.is_empty() => fields.push("request_ids", "required"),
        Some(ids) if ids.len() <= most => {}
        _ => fields.push("request_ids", "invalid"),
    }
    if input.approve.is_none() {
        fields.push("approve", "required");
    }
    let reason = input
        .reason
        .as_deref()
        .map(str::trim)
        .filter(|reason| !reason.is_empty());
    if reason.is_some_and(|reason| {
        input.approve == Some(true) || reason.chars().count() > REJECT_REASON_MAX_CHARS
    }) {
        fields.push("reason", "invalid");
    }
    fields.finish()?;
    let (Some(requests), Some(approve)) = (requests, input.approve) else {
        return Err(AppError::internal(
            "keputusan tidak lengkap setelah validasi",
        ));
    };
    Ok(Decision {
        exam,
        requests,
        approve,
        reason: reason.map(str::to_owned),
    })
}

fn hash(decision: &Decision) -> [u8; 32] {
    let ids: Vec<_> = decision.requests.iter().map(ToString::to_string).collect();
    let body = json!([
        decision.exam.to_string(),
        ids,
        decision.approve,
        decision.reason
    ]);
    request_hash(DECIDE_ROUTE, body.to_string().as_bytes())
}

/// Permintaan perangkat dan sesi siswa bagi pengawas.
#[derive(Clone)]
pub struct ManageDevices<E, D, X, P, A> {
    exams: E,
    requests: D,
    sessions: X,
    publisher: P,
    authorizer: A,
}

impl<E, D, X, P, A> ManageDevices<E, D, X, P, A>
where
    E: ExamStore,
    D: DeviceRequestStore,
    X: StudentSessions,
    P: EventPublisher,
    A: Authorizer,
{
    pub fn new(exams: E, requests: D, sessions: X, publisher: P, authorizer: A) -> Self {
        Self {
            exams,
            requests,
            sessions,
            publisher,
            authorizer,
        }
    }

    /// Bagian `exam` yang dicakup `devices:decide` pelaku.
    async fn permit(&self, who: &Principal, exam: ExamId) -> Result<ExamCoverage, AppError> {
        let exam = self
            .exams
            .find(who.tenant, exam)
            .await?
            .ok_or_else(|| AppError::not_found(exams::ENTITY))?;
        self.authorizer
            .exam_coverage(who, perm::DEVICES_DECIDE, &exams::exam_ref(&exam))
            .await
    }

    /// Satu halaman permintaan ujian, yang menunggu lebih dulu.
    pub async fn list(
        &self,
        who: &Principal,
        exam: ExamId,
        input: ListDeviceRequestsInput,
    ) -> Result<Page<DeviceRequestRow>, AppError> {
        let coverage = self.permit(who, exam).await?;
        let mut fields = Fields::default();
        let after = match input.cursor.as_deref() {
            None => Some(None),
            Some(cursor) => {
                let key =
                    decode_cursor::<DeviceRequestCursor>(cursor).and_then(DeviceRequestCursor::key);
                if key.is_none() {
                    fields.push("cursor", "invalid");
                }
                key.map(Some)
            }
        };
        let limit = page_limit(input.limit);
        if limit.is_none() {
            fields.push("limit", "invalid");
        }
        fields.finish()?;
        let (Some(after), Some(limit)) = (after, limit) else {
            return Err(AppError::internal("saringan permintaan tidak lengkap"));
        };
        let query = DeviceRequestQuery {
            after,
            fetch: limit.saturating_add(1),
        };
        let rows = self
            .requests
            .list(who.tenant, exam, &coverage, &query)
            .await?;
        Ok(Page::from_rows(rows, limit, DeviceRequestCursor::of))
    }

    /// Menyetujui atau menolak satu atau banyak permintaan.
    pub async fn decide(
        &self,
        who: &Principal,
        exam: ExamId,
        key: Uuid,
        input: DecideInput,
    ) -> Result<Decided, AppError> {
        let coverage = self.permit(who, exam).await?;
        let decision = decision(exam, &input)?;
        let request = IdempotentRequest {
            key,
            user: who.user,
            route: DECIDE_ROUTE,
            request_hash: hash(&decision),
        };
        let mut entry = AuditEntry::new(
            Actor::User(who.user),
            AuditAction::DeviceRequestDecide,
            Some(who.client_ip),
        );
        entry.resource_type = Some("exam".to_owned());
        entry.resource_id = Some(exam.to_string());
        entry
            .details
            .insert("approve".to_owned(), json!(decision.approve));
        if let Some(reason) = &decision.reason {
            entry.details.insert("reason".to_owned(), json!(reason));
        }
        match self
            .requests
            .decide(who.tenant, &decision, &coverage, &request, &entry)
            .await?
        {
            DecideOutcome::Decided { decided, students } => {
                if !decided.processed.is_empty() {
                    for audience in [StaffAudience::ExamStaff, StaffAudience::Staff] {
                        let event = Event::DeviceDecided {
                            audience,
                            exam,
                            students: students.clone(),
                        };
                        self.publisher.publish(who.tenant, &event).await;
                    }
                }
                Ok(decided)
            }
            DecideOutcome::Replayed(decided) => Ok(decided),
            DecideOutcome::KeyConflict => Err(AppError::Conflict {
                code: ConflictCode::IdempotencyConflict,
                details: json!({}),
            }),
        }
    }

    /// *Keluarkan sesi lama* (AUTH-07): semua perangkat siswa diputus dan perangkat ujiannya
    /// dilepas; status ujian tidak berubah. Berhasil juga bila siswa tidak punya sesi.
    pub async fn end_session(&self, who: &Principal, student: StudentId) -> Result<(), AppError> {
        let account = self
            .requests
            .student_account(who.tenant, student)
            .await?
            .ok_or_else(|| AppError::not_found("student"))?;
        let resource = Resource {
            tenant: who.tenant,
            target: Target::User(UserRef {
                id: account.user,
                class_id: Some(account.class.as_uuid()),
                exam: account.exam,
            }),
        };
        self.authorizer
            .authorize(who, perm::STUDENTS_END_SESSION, &resource)
            .await?;
        let mut entry = AuditEntry::new(
            Actor::User(who.user),
            AuditAction::StudentEndSession,
            Some(who.client_ip),
        );
        entry.resource_type = Some("student".to_owned());
        entry.resource_id = Some(student.to_string());
        self.sessions
            .end(who.tenant, account.user, Some(&entry))
            .await
    }
}

#[cfg(test)]
mod tests {
    use std::net::{IpAddr, Ipv4Addr};
    use std::sync::Mutex;

    use domain::device::DecisionSkip;
    use domain::exam::ExamToken;
    use domain::identity::{SessionId, UserId};
    use domain::master::{ClassId, ExamTypeId, SubjectId};
    use domain::question_bank::QuestionPackageId;
    use domain::tenant::TenantId;
    use shared::error::{DenyReason, ErrorCode};

    use super::*;
    use crate::ports::authz::{Action, EffectivePermissions, UserExamRef};
    use crate::ports::devices::StudentAccount;
    use crate::ports::exams::{
        Exam, ExamBody, ExamPortError, ExamQuery, ExamSaved, ExamScope, NewExam,
    };

    const TENANT: TenantId = TenantId::from_uuid(Uuid::from_u128(1));
    const PROCTOR: UserId = UserId::from_uuid(Uuid::from_u128(2));
    const OWNER: UserId = UserId::from_uuid(Uuid::from_u128(3));
    const EXAM: ExamId = ExamId::from_uuid(Uuid::from_u128(4));
    const STUDENT: StudentId = StudentId::from_uuid(Uuid::from_u128(5));
    const STUDENT_USER: UserId = UserId::from_uuid(Uuid::from_u128(6));
    const CLASS: ClassId = ClassId::from_uuid(Uuid::from_u128(7));
    const KEY: Uuid = Uuid::from_u128(8);
    const SITTING: UserExamRef = UserExamRef {
        id: EXAM.as_uuid(),
        session_slot_id: Some(Uuid::from_u128(20)),
        room_id: Some(Uuid::from_u128(21)),
    };

    fn who() -> Principal {
        Principal {
            tenant: TENANT,
            user: PROCTOR,
            session: SessionId::from_uuid(Uuid::from_u128(9)),
            impersonating: false,
            client_ip: IpAddr::V4(Ipv4Addr::LOCALHOST),
        }
    }

    fn request(n: u128) -> DeviceRequestId {
        DeviceRequestId::from_uuid(Uuid::from_u128(n))
    }

    #[derive(Default)]
    struct Fake {
        denied: bool,
        outcome: Option<DecideOutcome>,
        authorized: Mutex<Vec<(&'static str, Target)>>,
        decisions: Mutex<Vec<(Decision, IdempotentRequest, AuditEntry)>>,
        published: Mutex<Vec<Event>>,
        ended: Mutex<Vec<(UserId, Option<AuditEntry>)>>,
    }

    fn devices(fake: &Fake) -> ManageDevices<&Fake, &Fake, &Fake, &Fake, &Fake> {
        ManageDevices::new(fake, fake, fake, fake, fake)
    }

    impl Authorizer for &Fake {
        async fn authorize(
            &self,
            _: &Principal,
            action: Action,
            resource: &Resource,
        ) -> Result<(), AppError> {
            self.authorized
                .lock()
                .unwrap()
                .push((action.key, resource.target.clone()));
            if self.denied {
                Err(AppError::Forbidden {
                    reason: DenyReason::Forbidden,
                    details: json!({ "permission": action.key }),
                })
            } else {
                Ok(())
            }
        }

        async fn effective_permissions(
            &self,
            _: &Principal,
        ) -> Result<EffectivePermissions, AppError> {
            unreachable!()
        }
    }

    impl ExamStore for &Fake {
        async fn religions(&self, _: TenantId) -> Result<Vec<String>, ExamPortError> {
            unreachable!()
        }

        async fn list(
            &self,
            _: TenantId,
            _: &ExamScope,
            _: &ExamQuery,
        ) -> Result<Vec<Exam>, ExamPortError> {
            unreachable!()
        }

        async fn find(&self, _: TenantId, id: ExamId) -> Result<Option<Exam>, ExamPortError> {
            Ok((id == EXAM).then(|| Exam {
                id,
                body: ExamBody {
                    title: "PSAT".to_owned(),
                    subject_id: SubjectId::from_uuid(Uuid::from_u128(10)),
                    exam_type_id: ExamTypeId::from_uuid(Uuid::from_u128(11)),
                    package_id: QuestionPackageId::from_uuid(Uuid::from_u128(12)),
                    duration_minutes: 60,
                    kkm: 75,
                    shuffle_questions: false,
                    shuffle_options: false,
                    show_score: false,
                    hide_token: false,
                    session_windows: Vec::new(),
                    class_ids: Vec::new(),
                    religion_filter: None,
                    late_cut: false,
                },
                token: ExamToken::from_number(1),
                question_count: 0,
                session_slot_names: Vec::new(),
                created_by: OWNER,
                created_at: OffsetDateTime::UNIX_EPOCH,
                updated_at: OffsetDateTime::UNIX_EPOCH,
            }))
        }

        async fn create(
            &self,
            _: TenantId,
            _: &NewExam,
            _: &AuditEntry,
        ) -> Result<ExamSaved, ExamPortError> {
            unreachable!()
        }

        async fn update(
            &self,
            _: TenantId,
            _: ExamId,
            _: &ExamBody,
            _: bool,
            _: &AuditEntry,
        ) -> Result<ExamSaved, ExamPortError> {
            unreachable!()
        }

        async fn delete(
            &self,
            _: TenantId,
            _: ExamId,
            _: &AuditEntry,
        ) -> Result<bool, ExamPortError> {
            unreachable!()
        }
    }

    impl DeviceRequestStore for &Fake {
        async fn list(
            &self,
            _: TenantId,
            _: ExamId,
            _: &ExamCoverage,
            _: &DeviceRequestQuery,
        ) -> Result<Vec<DeviceRequestRow>, DevicePortError> {
            Ok(Vec::new())
        }

        async fn decide(
            &self,
            _: TenantId,
            decision: &Decision,
            _: &ExamCoverage,
            request: &IdempotentRequest,
            audit: &AuditEntry,
        ) -> Result<DecideOutcome, DevicePortError> {
            self.decisions
                .lock()
                .unwrap()
                .push((decision.clone(), request.clone(), audit.clone()));
            Ok(self
                .outcome
                .clone()
                .unwrap_or_else(|| DecideOutcome::Decided {
                    decided: Decided {
                        processed: decision.requests.clone(),
                        skipped: Vec::new(),
                    },
                    students: vec![STUDENT],
                }))
        }

        async fn student_account(
            &self,
            _: TenantId,
            student: StudentId,
        ) -> Result<Option<StudentAccount>, DevicePortError> {
            Ok((student == STUDENT).then_some(StudentAccount {
                user: STUDENT_USER,
                class: CLASS,
                exam: Some(SITTING),
            }))
        }
    }

    impl StudentSessions for &Fake {
        async fn end(
            &self,
            _: TenantId,
            user: UserId,
            audit: Option<&AuditEntry>,
        ) -> Result<(), AppError> {
            self.ended.lock().unwrap().push((user, audit.cloned()));
            Ok(())
        }
    }

    impl EventPublisher for &Fake {
        async fn publish(&self, _: TenantId, event: &Event) {
            self.published.lock().unwrap().push(event.clone());
        }
    }

    fn input(ids: &[u128], approve: bool) -> DecideInput {
        DecideInput {
            request_ids: ids.iter().map(|n| request(*n).to_string()).collect(),
            approve: Some(approve),
            reason: None,
        }
    }

    fn rejected(input: &DecideInput) -> serde_json::Value {
        let err = decision(EXAM, input).expect_err("ditolak");
        assert_eq!(err.code(), ErrorCode::ValidationFailed);
        err.public_details()["fields"].clone()
    }

    #[test]
    fn isi_keputusan_divalidasi() {
        let valid = decision(EXAM, &input(&[21, 20, 21], true)).expect("sah");
        assert_eq!(valid.requests, vec![request(21), request(20)]);

        let field = |field: &str, code: &str| json!([{ "field": field, "code": code }]);
        assert_eq!(
            rejected(&input(&[], true)),
            field("request_ids", "required")
        );
        let many: Vec<u128> = (1..=201).collect();
        assert_eq!(
            rejected(&input(&many, true)),
            field("request_ids", "invalid")
        );
        assert!(decision(EXAM, &input(&many[..200], true)).is_ok());

        let with = |approve: bool, reason: &str| DecideInput {
            reason: Some(reason.to_owned()),
            ..input(&[20], approve)
        };
        let longest = "é".repeat(REJECT_REASON_MAX_CHARS);
        let reason = |input: &DecideInput| decision(EXAM, input).expect("sah").reason;
        assert_eq!(
            reason(&with(false, &format!(" {longest} "))),
            Some(longest.clone())
        );
        assert_eq!(reason(&with(false, "  ")), None);
        assert_eq!(reason(&with(true, " ")), None);
        assert_eq!(
            rejected(&with(false, &format!("{longest}x"))),
            field("reason", "invalid")
        );
        assert_eq!(rejected(&with(true, "Boleh")), field("reason", "invalid"));
    }

    #[test]
    fn hash_membedakan_isi_keputusan() {
        let of = |input: &DecideInput| hash(&decision(EXAM, input).expect("sah"));
        let base = of(&input(&[20, 21], false));
        assert_eq!(base, of(&input(&[20, 21, 20], false)));
        for other in [
            input(&[20], false),
            input(&[20, 21], true),
            DecideInput {
                reason: Some("Tidak".to_owned()),
                ..input(&[20, 21], false)
            },
        ] {
            assert_ne!(base, of(&other));
        }
    }

    #[tokio::test]
    async fn keputusan_diperiksa_pada_ujian_dicatat_dan_dikabarkan_sekali() {
        let fake = Fake::default();
        let decided = devices(&fake)
            .decide(&who(), EXAM, KEY, input(&[20], true))
            .await
            .expect("diputuskan");
        assert_eq!(decided.processed, vec![request(20)]);
        {
            let authorized = fake.authorized.lock().unwrap();
            let [(action, Target::Exam(exam))] = authorized.as_slice() else {
                panic!("diperiksa pada ujian: {authorized:?}");
            };
            assert_eq!(*action, "devices:decide");
            assert_eq!((exam.id, exam.owner), (EXAM.as_uuid(), OWNER));
        }
        {
            let decisions = fake.decisions.lock().unwrap();
            let (_, request, audit) = &decisions[0];
            assert_eq!((request.key, request.user), (KEY, PROCTOR));
            assert_eq!(audit.action, AuditAction::DeviceRequestDecide);
            assert_eq!(audit.actor, Actor::User(PROCTOR));
            assert_eq!(audit.resource_id, Some(EXAM.to_string()));
        }
        assert_eq!(
            *fake.published.lock().unwrap(),
            [StaffAudience::ExamStaff, StaffAudience::Staff].map(|audience| {
                Event::DeviceDecided {
                    audience,
                    exam: EXAM,
                    students: vec![STUDENT],
                }
            })
        );
    }

    #[tokio::test]
    async fn tanpa_perubahan_tidak_ada_event() {
        let skipped = Decided {
            processed: Vec::new(),
            skipped: vec![(request(20), DecisionSkip::NotPending)],
        };
        let replayed = Decided {
            processed: vec![request(20)],
            skipped: Vec::new(),
        };
        for outcome in [
            DecideOutcome::Decided {
                decided: skipped,
                students: Vec::new(),
            },
            DecideOutcome::Replayed(replayed),
        ] {
            let fake = Fake {
                outcome: Some(outcome),
                ..Fake::default()
            };
            devices(&fake)
                .decide(&who(), EXAM, KEY, input(&[20], true))
                .await
                .expect("dijawab");
            assert!(fake.published.lock().unwrap().is_empty());
        }
        let fake = Fake {
            outcome: Some(DecideOutcome::KeyConflict),
            ..Fake::default()
        };
        let err = devices(&fake)
            .decide(&who(), EXAM, KEY, input(&[20], true))
            .await
            .expect_err("bentrok");
        assert_eq!(err.code(), ErrorCode::IdempotencyConflict);
    }

    #[tokio::test]
    async fn tanpa_izin_atau_ujian_tidak_ada_yang_diputuskan() {
        let denied = Fake {
            denied: true,
            ..Fake::default()
        };
        let err = devices(&denied)
            .decide(&who(), EXAM, KEY, input(&[20], true))
            .await
            .expect_err("ditolak");
        assert_eq!(err.code(), ErrorCode::Forbidden);
        let err = devices(&denied)
            .list(&who(), EXAM, ListDeviceRequestsInput::default())
            .await
            .expect_err("ditolak");
        assert_eq!(err.code(), ErrorCode::Forbidden);
        let err = devices(&denied)
            .end_session(&who(), STUDENT)
            .await
            .expect_err("ditolak");
        assert_eq!(err.code(), ErrorCode::Forbidden);
        assert!(denied.decisions.lock().unwrap().is_empty());
        assert!(denied.ended.lock().unwrap().is_empty());

        let fake = Fake::default();
        let missing = ExamId::from_uuid(Uuid::from_u128(99));
        let err = devices(&fake)
            .decide(&who(), missing, KEY, input(&[20], true))
            .await
            .expect_err("tidak ada");
        assert_eq!(err.code(), ErrorCode::NotFound);
        assert!(fake.authorized.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn saringan_daftar_divalidasi() {
        let fake = Fake::default();
        let bad = ListDeviceRequestsInput {
            cursor: Some("zz".to_owned()),
            limit: Some(0),
        };
        let err = devices(&fake)
            .list(&who(), EXAM, bad)
            .await
            .expect_err("ditolak");
        assert_eq!(
            err.public_details()["fields"],
            json!([
                { "field": "cursor", "code": "invalid" },
                { "field": "limit", "code": "invalid" },
            ])
        );
    }

    #[tokio::test]
    async fn keluarkan_sesi_lama_dicatat_dengan_pelaku() {
        let fake = Fake::default();
        devices(&fake)
            .end_session(&who(), STUDENT)
            .await
            .expect("dikeluarkan");
        assert_eq!(
            *fake.authorized.lock().unwrap(),
            vec![(
                "students:end_session",
                Target::User(UserRef {
                    id: STUDENT_USER,
                    class_id: Some(CLASS.as_uuid()),
                    exam: Some(SITTING),
                })
            )]
        );
        {
            let ended = fake.ended.lock().unwrap();
            let (user, Some(audit)) = &ended[0] else {
                panic!("tanpa audit");
            };
            assert_eq!(*user, STUDENT_USER);
            assert_eq!(audit.action, AuditAction::StudentEndSession);
            assert_eq!(audit.actor, Actor::User(PROCTOR));
            assert_eq!(audit.resource_id, Some(STUDENT.to_string()));
        }

        let missing = StudentId::from_uuid(Uuid::from_u128(98));
        let err = devices(&fake)
            .end_session(&who(), missing)
            .await
            .expect_err("tidak ada");
        assert_eq!(err.code(), ErrorCode::NotFound);
    }
}
