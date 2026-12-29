//! Ujian (PRD EXM-01..03, 05..08; Q-128, Q-129 opsi a).
//!
//! - **Lihat:** mengikuti cakupan grant `exams:view`: cakupan tenant melihat semua ujian, cakupan
//!   `exam`/`exam_session`/`exam_room` ujian itu, cakupan `subject` ujian bermapel itu, cakupan
//!   `class` ujian yang memuat kelas itu. Ujian yang tidak ada atau tidak terlihat dijawab
//!   `not_found` (`exam`).
//! - **Jadwal, kelas, agama:** sesi dan kelas harus ada dan belum dihapus; agama dicocokkan dengan
//!   daftar tenant, termasuk ejaan lain (Q-129).
//! - **SSD konflik kepentingan:** mengganti paket ke paket milik Pengawas ujian ini ditolak
//!   `constraint_violation` `ssd_package_author_proctor` bila batasannya menyala.
//! - **Buat:** `exams:create` pada tenant; paket harus terlihat oleh pelaku (aturan lihat paket
//!   Q-125) dan bermapel serta berjenis ujian sama dengan ujian.
//! - **Ubah, hapus:** `exams:update` / `exams:delete` pada ujian (ABAC-02: pemilik dan cabang
//!   kurikulum).
//! - **Token:** 6 digit dari CSPRNG saat dibuat, dibuat ulang lewat `regenerate_token`; nilainya
//!   tidak pernah masuk audit.

use domain::audit::{Actor, AuditAction};
use domain::authz::catalog::perm;
use domain::authz::constraints::{AssignmentScope, ConstraintCode};
pub use domain::exam::WindowDraft;
use domain::exam::{DRAFT_STATUS, ExamDraft, ExamId, validate_exam};
use domain::master::{ClassId, ExamTypeId, SubjectId};
use domain::question_bank::QuestionPackageId;
use serde::{Deserialize, Serialize};
use serde_json::json;
use shared::error::{AppError, DenyReason, ErrorCode};
use shared::pagination::{Page, decode_cursor, page_limit};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::master::{Fields, field};
use crate::ports::audit::AuditEntry;
use crate::ports::authz::{Authorizer, ExamRef, Principal, Resource, Target};
use crate::ports::exams::{
    Exam, ExamBody, ExamPortError, ExamQuery, ExamSaved, ExamScope, ExamStore, NewExam,
};
use crate::ports::question_packages::QuestionPackageStore;
use crate::question_bank::packages::ManagePackages;
use crate::rbac::violation;

impl From<ExamPortError> for AppError {
    fn from(err: ExamPortError) -> Self {
        AppError::internal(err)
    }
}

/// Nama entitas di galat `not_found`.
pub(crate) const ENTITY: &str = "exam";

/// `resource_type` entri audit.
const RESOURCE_TYPE: &str = "exam";

/// Saringan `GET /admin/exams`, belum divalidasi.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ListExamsInput {
    pub cursor: Option<String>,
    pub limit: Option<u32>,
}

/// Body `POST /admin/exams` dan `PUT /admin/exams/{id}`, belum divalidasi.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ExamInput {
    pub title: String,
    pub subject_id: Option<String>,
    pub exam_type_id: Option<String>,
    pub package_id: Option<String>,
    pub duration_minutes: Option<i64>,
    pub kkm: Option<i64>,
    pub shuffle_questions: bool,
    pub shuffle_options: bool,
    pub show_score: bool,
    pub hide_token: bool,
    pub session_windows: Vec<WindowDraft>,
    pub class_ids: Vec<String>,
    /// `None` = semua agama.
    pub religion_filter: Option<String>,
    pub late_cut: bool,
}

/// Hasil store yang bukan `Saved`/`NotFound` menjadi galat untuk pengguna.
fn rejected(saved: ExamSaved) -> AppError {
    match saved {
        ExamSaved::Saved(_) => AppError::internal("ujian tersimpan dilaporkan ditolak"),
        ExamSaved::NotFound => AppError::not_found(ENTITY),
        ExamSaved::PackageUnavailable => field("package_id", "invalid"),
        ExamSaved::UnknownRefs { sessions, classes } => {
            let mut fields = Fields::default();
            for at in sessions {
                fields.push(&format!("session_windows[{at}].session_slot_id"), "invalid");
            }
            for at in classes {
                fields.push(&format!("class_ids[{at}]"), "invalid");
            }
            match fields.finish() {
                Err(err) => err,
                Ok(()) => AppError::internal("rujukan ujian ditolak tanpa posisi"),
            }
        }
        ExamSaved::ConflictOfInterest { constraint_id } => violation(
            ConstraintCode::SsdPackageAuthorProctor,
            Some(("constraint_id", json!(constraint_id.to_string()))),
        ),
    }
}

/// Kunci cursor daftar ujian: waktu dibuat (nanodetik Unix) dan ID.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
struct ExamCursor {
    created_at: i128,
    id: u128,
}

impl ExamCursor {
    fn of(exam: &Exam) -> Self {
        Self {
            created_at: exam.created_at.unix_timestamp_nanos(),
            id: exam.id.as_uuid().as_u128(),
        }
    }

    fn key(self) -> Option<(OffsetDateTime, ExamId)> {
        Some((
            OffsetDateTime::from_unix_timestamp_nanos(self.created_at).ok()?,
            ExamId::from_uuid(Uuid::from_u128(self.id)),
        ))
    }
}

fn audit(who: &Principal, action: AuditAction, id: ExamId) -> AuditEntry {
    let mut entry = AuditEntry::new(Actor::User(who.user), action, Some(who.client_ip));
    entry.resource_type = Some(RESOURCE_TYPE.to_owned());
    entry.resource_id = Some(id.to_string());
    entry
}

/// Sumber daya Cedar ujian: pemilik untuk ABAC-02, mapel untuk cakupan grant.
pub(crate) fn resource(who: &Principal, exam: &Exam) -> Resource {
    Resource {
        tenant: who.tenant,
        target: Target::Exam(exam_ref(exam)),
    }
}

pub(crate) fn exam_ref(exam: &Exam) -> ExamRef {
    ExamRef {
        id: exam.id.as_uuid(),
        owner: exam.created_by,
        status: DRAFT_STATUS.to_owned(),
        class_id: None,
        subject_id: Some(exam.body.subject_id.as_uuid()),
    }
}

/// UUID wajib dari teks; yang kosong atau tidak sah dicatat pada `name`.
fn uuid_field(fields: &mut Fields, name: &str, text: Option<&str>) -> Option<Uuid> {
    match text.map(str::trim) {
        None | Some("") => {
            fields.push(name, "required");
            None
        }
        Some(text) => {
            let id = Uuid::parse_str(text).ok();
            if id.is_none() {
                fields.push(name, "invalid");
            }
            id
        }
    }
}

/// Kelola ujian tenant.
#[derive(Clone)]
pub struct ManageExams<P, S, A> {
    packages: ManagePackages<P, A>,
    store: S,
}

impl<P, S, A> ManageExams<P, S, A>
where
    P: QuestionPackageStore,
    S: ExamStore,
    A: Authorizer,
{
    pub fn new(packages: ManagePackages<P, A>, store: S) -> Self {
        Self { packages, store }
    }

    /// Ujian yang terlihat oleh pelaku; tanpa grant `exams:view` sama sekali ditolak.
    async fn scope(&self, who: &Principal) -> Result<ExamScope, AppError> {
        let effective = self.packages.authorizer.effective_permissions(who).await?;
        let mut scope = ExamScope::default();
        let mut granted = false;
        for grant in effective
            .grants
            .iter()
            .filter(|grant| grant.permission == perm::EXAMS_VIEW.key)
        {
            granted = true;
            match grant.scope {
                AssignmentScope::Tenant => scope.all = true,
                AssignmentScope::Exam { exam_id }
                | AssignmentScope::ExamSession { exam_id, .. }
                | AssignmentScope::ExamRoom { exam_id, .. } => {
                    scope.exams.push(ExamId::from_uuid(exam_id));
                }
                AssignmentScope::Subject { subject_id } => {
                    scope.subjects.push(SubjectId::from_uuid(subject_id));
                }
                AssignmentScope::Class { class_id } => {
                    scope.classes.push(ClassId::from_uuid(class_id));
                }
            }
        }
        if !granted {
            return Err(AppError::Forbidden {
                reason: DenyReason::Forbidden,
                details: json!({ "permission": perm::EXAMS_VIEW.key }),
            });
        }
        scope.exams.sort();
        scope.exams.dedup();
        scope.subjects.sort();
        scope.subjects.dedup();
        scope.classes.sort();
        scope.classes.dedup();
        Ok(scope)
    }

    /// Ujian yang ada dan terlihat oleh pelaku; selain itu `not_found` (`exam`).
    async fn visible(&self, who: &Principal, id: ExamId) -> Result<Exam, AppError> {
        let scope = self.scope(who).await?;
        self.store
            .find(who.tenant, id)
            .await?
            .filter(|exam| scope.contains(exam))
            .ok_or(AppError::not_found(ENTITY))
    }

    /// Field ujian tervalidasi; paket harus terlihat oleh pelaku dan bermapel serta berjenis
    /// ujian sama dengan ujian. Keberadaan sesi dan kelas dicek store saat menyimpan.
    async fn prepare(&self, who: &Principal, input: ExamInput) -> Result<ExamBody, AppError> {
        let mut fields = Fields::default();
        let religions = match input.religion_filter {
            Some(_) => self.store.religions(who.tenant).await?,
            None => Vec::new(),
        };
        let valid = validate_exam(
            ExamDraft {
                title: input.title,
                duration_minutes: input.duration_minutes,
                kkm: input.kkm,
                session_windows: input.session_windows,
                class_ids: input.class_ids,
                religion_filter: input.religion_filter,
            },
            &religions,
        );
        if let Err(issues) = &valid {
            for (name, code) in issues {
                fields.push(name, code);
            }
        }
        let subject = uuid_field(&mut fields, "subject_id", input.subject_id.as_deref())
            .map(SubjectId::from_uuid);
        let exam_type = uuid_field(&mut fields, "exam_type_id", input.exam_type_id.as_deref())
            .map(ExamTypeId::from_uuid);
        let package = uuid_field(&mut fields, "package_id", input.package_id.as_deref())
            .map(QuestionPackageId::from_uuid);
        fields.finish()?;
        let (Ok(valid), Some(subject), Some(exam_type), Some(package)) =
            (valid, subject, exam_type, package)
        else {
            return Err(AppError::internal("ujian tidak lengkap setelah validasi"));
        };
        let package = match self.packages.visible(who, package).await {
            Ok((package, _)) => package,
            Err(err) if matches!(err.code(), ErrorCode::NotFound | ErrorCode::Forbidden) => {
                return Err(field("package_id", "invalid"));
            }
            Err(err) => return Err(err),
        };
        let mut fields = Fields::default();
        if package.subject_id != subject {
            fields.push("subject_id", "invalid");
        }
        if package.exam_type_id != exam_type {
            fields.push("exam_type_id", "invalid");
        }
        fields.finish()?;
        Ok(ExamBody {
            title: valid.title,
            subject_id: subject,
            exam_type_id: exam_type,
            package_id: package.id,
            duration_minutes: valid.duration_minutes,
            kkm: valid.kkm,
            shuffle_questions: input.shuffle_questions,
            shuffle_options: input.shuffle_options,
            show_score: input.show_score,
            hide_token: input.hide_token,
            session_windows: valid.session_windows,
            class_ids: valid.class_ids,
            religion_filter: valid.religion_filter,
            late_cut: input.late_cut,
        })
    }

    /// Satu halaman ujian yang terlihat oleh pelaku, urut `created_at, id`.
    pub async fn list(
        &self,
        who: &Principal,
        input: ListExamsInput,
    ) -> Result<Page<Exam>, AppError> {
        let mut fields = Fields::default();
        let after = match input.cursor.as_deref() {
            None => Some(None),
            Some(cursor) => match decode_cursor::<ExamCursor>(cursor).and_then(ExamCursor::key) {
                Some(key) => Some(Some(key)),
                None => {
                    fields.push("cursor", "invalid");
                    None
                }
            },
        };
        let limit = page_limit(input.limit);
        if limit.is_none() {
            fields.push("limit", "invalid");
        }
        fields.finish()?;
        let (Some(after), Some(limit)) = (after, limit) else {
            return Err(AppError::internal("saringan ujian tidak lengkap"));
        };
        let scope = self.scope(who).await?;
        let query = ExamQuery {
            after,
            fetch: limit.saturating_add(1),
        };
        let rows = self.store.list(who.tenant, &scope, &query).await?;
        Ok(Page::from_rows(rows, limit, ExamCursor::of))
    }

    /// Satu ujian yang terlihat oleh pelaku.
    pub async fn get(&self, who: &Principal, id: ExamId) -> Result<Exam, AppError> {
        self.visible(who, id).await
    }

    /// Ujian baru dengan token 6 digit dan daftar soal dari paket.
    pub async fn create(&self, who: &Principal, input: ExamInput) -> Result<Exam, AppError> {
        self.packages
            .authorizer
            .authorize(who, perm::EXAMS_CREATE, &Resource::tenant(who.tenant))
            .await?;
        let body = self.prepare(who, input).await?;
        let id = ExamId::from_uuid(Uuid::now_v7());
        let entry = audit(who, AuditAction::ExamCreate, id);
        let exam = NewExam {
            id,
            body,
            created_by: who.user,
        };
        match self.store.create(who.tenant, &exam, &entry).await? {
            ExamSaved::Saved(exam) => Ok(*exam),
            ExamSaved::NotFound => Err(AppError::internal("ujian baru dilaporkan tidak ada")),
            other => Err(rejected(other)),
        }
    }

    /// Mengganti semua field ujian; token dibuat ulang bila `regenerate_token`.
    pub async fn update(
        &self,
        who: &Principal,
        id: ExamId,
        input: ExamInput,
        regenerate_token: bool,
    ) -> Result<Exam, AppError> {
        let exam = self.visible(who, id).await?;
        self.packages
            .authorizer
            .authorize(who, perm::EXAMS_UPDATE, &resource(who, &exam))
            .await?;
        let body = self.prepare(who, input).await?;
        let mut entry = audit(who, AuditAction::ExamUpdate, id);
        if regenerate_token {
            entry
                .details
                .insert("token_regenerated".to_owned(), json!(true));
        }
        match self
            .store
            .update(who.tenant, id, &body, regenerate_token, &entry)
            .await?
        {
            ExamSaved::Saved(exam) => Ok(*exam),
            other => Err(rejected(other)),
        }
    }

    /// Soft delete ujian.
    pub async fn delete(&self, who: &Principal, id: ExamId) -> Result<(), AppError> {
        let exam = self.visible(who, id).await?;
        self.packages
            .authorizer
            .authorize(who, perm::EXAMS_DELETE, &resource(who, &exam))
            .await?;
        let entry = audit(who, AuditAction::ExamDelete, id);
        if self.store.delete(who.tenant, id, &entry).await? {
            Ok(())
        } else {
            Err(AppError::not_found(ENTITY))
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use domain::authz::RoleId;
    use domain::exam::ExamToken;
    use domain::identity::UserId;
    use domain::tenant::TenantId;

    use super::*;
    use crate::ports::authz::{Action, EffectivePermissions, Grant};
    use crate::question_bank::packages::tests::{
        GURU, OTHER, PACKAGE, fields, guru, package, pairs, principal,
    };

    const EXAM: ExamId = ExamId::from_uuid(Uuid::from_u128(50));
    const OTHER_SUBJECT: Uuid = Uuid::from_u128(51);

    /// `allow`: izin yang lolos `authorize`; `exam_scopes`: cakupan grant `exams:view`.
    struct Auth {
        allow: Vec<&'static str>,
        exam_scopes: Vec<AssignmentScope>,
        authorized: Mutex<Vec<(&'static str, Option<UserId>)>>,
    }

    fn exam_auth(exam_scopes: Vec<AssignmentScope>) -> Auth {
        Auth {
            allow: vec!["exams:create", "exams:update", "exams:delete"],
            exam_scopes,
            authorized: Mutex::new(Vec::new()),
        }
    }

    fn grant(permission: &str, scope: AssignmentScope) -> Grant {
        Grant {
            permission: permission.to_owned(),
            role: RoleId::from_uuid(Uuid::from_u128(10)),
            scope,
            via_admin_branch: false,
            via_curriculum_branch: false,
        }
    }

    impl Authorizer for &Auth {
        async fn authorize(
            &self,
            _: &Principal,
            action: Action,
            resource: &Resource,
        ) -> Result<(), AppError> {
            let owner = match &resource.target {
                Target::Exam(exam) => {
                    assert_eq!(exam.status, DRAFT_STATUS);
                    Some(exam.owner)
                }
                _ => None,
            };
            self.authorized.lock().unwrap().push((action.key, owner));
            if self.allow.contains(&action.key) {
                Ok(())
            } else {
                Err(AppError::Forbidden {
                    reason: DenyReason::Forbidden,
                    details: json!({ "permission": action.key }),
                })
            }
        }

        async fn effective_permissions(
            &self,
            _: &Principal,
        ) -> Result<EffectivePermissions, AppError> {
            let mut grants = vec![grant("questions:view", AssignmentScope::Tenant)];
            grants.extend(
                self.exam_scopes
                    .iter()
                    .map(|scope| grant("exams:view", *scope)),
            );
            Ok(EffectivePermissions {
                epoch: 1,
                session_epoch: 1,
                roles: Vec::new(),
                grants,
                valid_until: None,
            })
        }
    }

    #[derive(Default)]
    struct Store {
        existing: Option<Exam>,
        unavailable: bool,
        /// Hasil `create`/`update` selain `Saved`.
        refusal: Option<ExamSaved>,
        deleted: bool,
        scopes: Mutex<Vec<ExamScope>>,
        created: Mutex<Vec<(NewExam, AuditEntry)>>,
        updated: Mutex<Vec<(ExamBody, bool, AuditEntry)>>,
    }

    fn body() -> ExamBody {
        let package = package(GURU, Vec::new());
        ExamBody {
            title: "PSAT Bahasa Inggris".to_owned(),
            subject_id: package.subject_id,
            exam_type_id: package.exam_type_id,
            package_id: PACKAGE,
            duration_minutes: 90,
            kkm: 75,
            shuffle_questions: false,
            shuffle_options: false,
            show_score: false,
            hide_token: false,
            session_windows: Vec::new(),
            class_ids: Vec::new(),
            religion_filter: None,
            late_cut: false,
        }
    }

    const CLASS: Uuid = Uuid::from_u128(60);
    const SLOT: &str = "00000000-0000-0000-0000-000000000061";

    fn stored(owner: UserId) -> Exam {
        Exam {
            id: EXAM,
            body: body(),
            token: ExamToken::from_number(123_456),
            question_count: 3,
            session_slot_names: Vec::new(),
            created_by: owner,
            created_at: OffsetDateTime::UNIX_EPOCH,
            updated_at: OffsetDateTime::UNIX_EPOCH,
        }
    }

    impl ExamStore for &Store {
        async fn religions(&self, _: TenantId) -> Result<Vec<String>, ExamPortError> {
            Ok(["Islam", "Kristen", "Buddha"].map(str::to_owned).to_vec())
        }

        async fn list(
            &self,
            _: TenantId,
            scope: &ExamScope,
            _: &ExamQuery,
        ) -> Result<Vec<Exam>, ExamPortError> {
            self.scopes.lock().unwrap().push(scope.clone());
            Ok(self.existing.clone().into_iter().collect())
        }

        async fn find(&self, _: TenantId, _: ExamId) -> Result<Option<Exam>, ExamPortError> {
            Ok(self.existing.clone())
        }

        async fn create(
            &self,
            _: TenantId,
            exam: &NewExam,
            audit: &AuditEntry,
        ) -> Result<ExamSaved, ExamPortError> {
            self.created
                .lock()
                .unwrap()
                .push((exam.clone(), audit.clone()));
            if self.unavailable {
                return Ok(ExamSaved::PackageUnavailable);
            }
            if let Some(refusal) = &self.refusal {
                return Ok(refusal.clone());
            }
            Ok(ExamSaved::Saved(Box::new(Exam {
                id: exam.id,
                body: exam.body.clone(),
                ..stored(exam.created_by)
            })))
        }

        async fn update(
            &self,
            _: TenantId,
            _: ExamId,
            body: &ExamBody,
            regenerate_token: bool,
            audit: &AuditEntry,
        ) -> Result<ExamSaved, ExamPortError> {
            self.updated
                .lock()
                .unwrap()
                .push((body.clone(), regenerate_token, audit.clone()));
            if let Some(refusal) = &self.refusal {
                return Ok(refusal.clone());
            }
            Ok(match &self.existing {
                Some(exam) => ExamSaved::Saved(Box::new(Exam {
                    body: body.clone(),
                    ..exam.clone()
                })),
                None => ExamSaved::NotFound,
            })
        }

        async fn delete(
            &self,
            _: TenantId,
            _: ExamId,
            _: &AuditEntry,
        ) -> Result<bool, ExamPortError> {
            Ok(self.deleted)
        }
    }

    fn input() -> ExamInput {
        let body = body();
        ExamInput {
            title: " PSAT Bahasa Inggris ".to_owned(),
            subject_id: Some(body.subject_id.to_string()),
            exam_type_id: Some(body.exam_type_id.to_string()),
            package_id: Some(PACKAGE.to_string()),
            duration_minutes: Some(90),
            kkm: Some(75),
            hide_token: true,
            ..ExamInput::default()
        }
    }

    #[tokio::test]
    async fn buat_memeriksa_paket_dan_mencatat_audit() {
        let fake = guru(Some(package(GURU, Vec::new())));
        let auth = exam_auth(vec![AssignmentScope::Tenant]);
        let store = Store::default();
        let uc = ManageExams::new(ManagePackages::new(&fake, &auth), &store);
        let exam = uc.create(&principal(GURU), input()).await.unwrap();
        assert_eq!(exam.body.title, "PSAT Bahasa Inggris");
        assert!(exam.body.hide_token);
        assert_eq!(*auth.authorized.lock().unwrap(), [("exams:create", None)]);
        let created = store.created.lock().unwrap();
        let (new, entry) = &created[0];
        assert_eq!(new.body.package_id, PACKAGE);
        assert_eq!(new.created_by, GURU);
        assert_eq!(entry.action, AuditAction::ExamCreate);
        assert_eq!(entry.resource_id, Some(new.id.to_string()));
        assert!(entry.details.is_empty());
    }

    #[tokio::test]
    async fn galat_field_isi_mapel_jenis_dan_paket() {
        let fake = guru(Some(package(GURU, Vec::new())));
        let auth = exam_auth(vec![AssignmentScope::Tenant]);
        let store = Store::default();
        let uc = ManageExams::new(ManagePackages::new(&fake, &auth), &store);
        let who = principal(GURU);
        let err = uc.create(&who, ExamInput::default()).await.unwrap_err();
        assert_eq!(
            fields(&err),
            pairs(&[
                ("title", "required"),
                ("duration_minutes", "required"),
                ("kkm", "required"),
                ("subject_id", "required"),
                ("exam_type_id", "required"),
                ("package_id", "required"),
            ])
        );
        let mismatch = ExamInput {
            subject_id: Some(OTHER_SUBJECT.to_string()),
            exam_type_id: Some(OTHER_SUBJECT.to_string()),
            ..input()
        };
        let err = uc.create(&who, mismatch).await.unwrap_err();
        assert_eq!(
            fields(&err),
            pairs(&[("subject_id", "invalid"), ("exam_type_id", "invalid")])
        );
        assert!(store.created.lock().unwrap().is_empty());

        let hidden = guru(Some(package(OTHER, Vec::new())));
        let uc = ManageExams::new(ManagePackages::new(&hidden, &auth), &store);
        let err = uc.create(&who, input()).await.unwrap_err();
        assert_eq!(fields(&err), pairs(&[("package_id", "invalid")]));

        let gone = Store {
            unavailable: true,
            ..Store::default()
        };
        let uc = ManageExams::new(ManagePackages::new(&fake, &auth), &gone);
        let err = uc.create(&who, input()).await.unwrap_err();
        assert_eq!(fields(&err), pairs(&[("package_id", "invalid")]));
    }

    #[tokio::test]
    async fn lihat_mengikuti_cakupan_grant() {
        let fake = guru(None);
        let mut exam = stored(OTHER);
        exam.body.class_ids = vec![ClassId::from_uuid(CLASS)];
        let store = Store {
            existing: Some(exam),
            ..Store::default()
        };
        let who = principal(GURU);
        let subject = body().subject_id.as_uuid();
        for (scopes, visible) in [
            (vec![AssignmentScope::Tenant], true),
            (
                vec![AssignmentScope::Exam {
                    exam_id: EXAM.as_uuid(),
                }],
                true,
            ),
            (
                vec![AssignmentScope::Subject {
                    subject_id: subject,
                }],
                true,
            ),
            (
                vec![AssignmentScope::Subject {
                    subject_id: OTHER_SUBJECT,
                }],
                false,
            ),
            (
                vec![AssignmentScope::Class {
                    class_id: OTHER_SUBJECT,
                }],
                false,
            ),
            (vec![AssignmentScope::Class { class_id: CLASS }], true),
        ] {
            let auth = exam_auth(scopes.clone());
            let uc = ManageExams::new(ManagePackages::new(&fake, &auth), &store);
            let got = uc.get(&who, EXAM).await;
            assert_eq!(got.is_ok(), visible, "{scopes:?}");
            if let Err(err) = got {
                assert!(
                    matches!(err, AppError::NotFound { entity: ENTITY }),
                    "{err:?}"
                );
            }
        }
        let auth = exam_auth(vec![
            AssignmentScope::Subject {
                subject_id: subject,
            },
            AssignmentScope::Class { class_id: CLASS },
            AssignmentScope::Class { class_id: CLASS },
        ]);
        let uc = ManageExams::new(ManagePackages::new(&fake, &auth), &store);
        uc.list(&who, ListExamsInput::default()).await.unwrap();
        assert_eq!(
            store.scopes.lock().unwrap().last(),
            Some(&ExamScope {
                all: false,
                exams: Vec::new(),
                subjects: vec![SubjectId::from_uuid(subject)],
                classes: vec![ClassId::from_uuid(CLASS)],
            })
        );

        let none = exam_auth(Vec::new());
        let uc = ManageExams::new(ManagePackages::new(&fake, &none), &store);
        let err = uc.get(&who, EXAM).await.unwrap_err();
        assert_eq!(err.code(), ErrorCode::Forbidden);
    }

    #[tokio::test]
    async fn ubah_dan_hapus_diotorisasi_pada_ujian_tanpa_nilai_token_di_audit() {
        let fake = guru(Some(package(GURU, Vec::new())));
        let auth = exam_auth(vec![AssignmentScope::Tenant]);
        let store = Store {
            existing: Some(stored(GURU)),
            ..Store::default()
        };
        let uc = ManageExams::new(ManagePackages::new(&fake, &auth), &store);
        let who = principal(GURU);
        let exam = uc.update(&who, EXAM, input(), true).await.unwrap();
        assert!(exam.body.hide_token);
        let (_, regenerate, entry) = store.updated.lock().unwrap()[0].clone();
        assert!(regenerate);
        assert_eq!(entry.action, AuditAction::ExamUpdate);
        assert_eq!(entry.details["token_regenerated"], json!(true));
        assert!(!format!("{entry:?}").contains("123456"));

        let err = uc.delete(&who, EXAM).await.unwrap_err();
        assert!(matches!(err, AppError::NotFound { entity: ENTITY }));
        assert_eq!(
            *auth.authorized.lock().unwrap(),
            [("exams:update", Some(GURU)), ("exams:delete", Some(GURU))]
        );

        let mut denied = exam_auth(vec![AssignmentScope::Tenant]);
        denied.allow = Vec::new();
        let uc = ManageExams::new(ManagePackages::new(&fake, &denied), &store);
        let err = uc.update(&who, EXAM, input(), false).await.unwrap_err();
        assert_eq!(err.code(), ErrorCode::Forbidden);
        assert_eq!(store.updated.lock().unwrap().len(), 1);
    }

    #[tokio::test]
    async fn jadwal_kelas_dan_agama_diteruskan_ke_store() {
        let fake = guru(Some(package(GURU, Vec::new())));
        let auth = exam_auth(vec![AssignmentScope::Tenant]);
        let store = Store::default();
        let uc = ManageExams::new(ManagePackages::new(&fake, &auth), &store);
        let filled = ExamInput {
            session_windows: vec![WindowDraft {
                session_slot_id: Some(SLOT.to_owned()),
                starts_at: Some("2027-01-11T07:30:00+07:00".to_owned()),
                ends_at: Some("2027-01-11T09:00:00+07:00".to_owned()),
            }],
            class_ids: vec![CLASS.to_string()],
            religion_filter: Some(" budha ".to_owned()),
            late_cut: true,
            ..input()
        };
        let exam = uc.create(&principal(GURU), filled).await.unwrap();
        assert_eq!(exam.body.religion_filter.as_deref(), Some("Buddha"));
        assert!(exam.body.late_cut);
        assert_eq!(exam.body.class_ids, [ClassId::from_uuid(CLASS)]);
        assert_eq!(
            exam.body.session_windows[0].session_slot_id.to_string(),
            SLOT
        );

        let err = uc
            .create(
                &principal(GURU),
                ExamInput {
                    religion_filter: Some("Hindu".to_owned()),
                    ..input()
                },
            )
            .await
            .unwrap_err();
        assert_eq!(fields(&err), pairs(&[("religion_filter", "invalid")]));
    }

    #[tokio::test]
    async fn rujukan_tidak_dikenal_dan_konflik_kepentingan_menjadi_galat() {
        let fake = guru(Some(package(GURU, Vec::new())));
        let auth = exam_auth(vec![AssignmentScope::Tenant]);
        let who = principal(GURU);
        let unknown = Store {
            refusal: Some(ExamSaved::UnknownRefs {
                sessions: vec![0],
                classes: vec![1, 2],
            }),
            ..Store::default()
        };
        let uc = ManageExams::new(ManagePackages::new(&fake, &auth), &unknown);
        let err = uc.create(&who, input()).await.unwrap_err();
        assert_eq!(
            fields(&err),
            pairs(&[
                ("session_windows[0].session_slot_id", "invalid"),
                ("class_ids[1]", "invalid"),
                ("class_ids[2]", "invalid"),
            ])
        );

        let constraint_id = Uuid::from_u128(70);
        let conflict = Store {
            existing: Some(stored(GURU)),
            refusal: Some(ExamSaved::ConflictOfInterest { constraint_id }),
            ..Store::default()
        };
        let uc = ManageExams::new(ManagePackages::new(&fake, &auth), &conflict);
        let err = uc.update(&who, EXAM, input(), false).await.unwrap_err();
        assert_eq!(err.code(), ErrorCode::ConstraintViolation);
        let AppError::Conflict { details, .. } = err else {
            panic!("bukan konflik: {err:?}");
        };
        assert_eq!(details["constraint"], json!("ssd_package_author_proctor"));
        assert_eq!(details["constraint_id"], json!(constraint_id.to_string()));
    }
}
