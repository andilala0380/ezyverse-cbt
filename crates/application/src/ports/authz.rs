//! Port otorisasi (BE §9.6–9.8; PRD 3.5, 3.6). Implementasi Cedar di
//! `infrastructure::cedar`; handler dan use case hanya memanggil [`Authorizer::authorize`].

use std::collections::BTreeSet;
use std::error::Error as StdError;
use std::future::Future;
use std::net::IpAddr;

use domain::authz::catalog::PermissionDef;
use domain::authz::constraints::{AssignmentScope, ScopeRefs};
use domain::authz::exam_coverage::ExamCoverage;
use domain::authz::policy::PolicyMode;
use domain::authz::{ResourceKind, RoleId};
use domain::identity::{SessionId, UserId};
use domain::tenant::TenantId;
use shared::error::AppError;
use time::OffsetDateTime;
use uuid::Uuid;

use super::audit::AuditEntry;
use super::identity::Account;

/// Pelaku sebuah keputusan: pengguna terautentikasi dalam satu sesi.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Principal {
    pub tenant: TenantId,
    pub user: UserId,
    pub session: SessionId,
    /// Sesi impersonasi staf platform (ABAC-04, PLT-04): `user` adalah ID pengguna platform dan
    /// `session` ID sesi impersonasi; izinnya hanya dari peran Support (Q-101).
    pub impersonating: bool,
    pub client_ip: IpAddr,
}

/// Action = satu izin katalog (BE §9.6: satu action per kunci izin).
pub type Action = &'static PermissionDef;

/// Ujian sebagai sumber daya. Atribut diisi tugas yang membuat tabel ujian (F1-08, Q-065).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExamRef {
    pub id: Uuid,
    /// `created_by` (ABAC-02).
    pub owner: UserId,
    pub status: String,
    pub class_id: Option<Uuid>,
    pub subject_id: Option<Uuid>,
}

/// Bagian ujian yang dicakup satu penugasan sesi atau ruang.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExamPartRef {
    pub exam: ExamRef,
    pub session_slot_id: Option<Uuid>,
    pub room_id: Option<Uuid>,
}

/// Peserta ujian sebagai sumber daya.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParticipantRef {
    pub id: Uuid,
    pub exam: ExamRef,
    pub session_slot_id: Option<Uuid>,
    pub room_id: Option<Uuid>,
    pub class_id: Option<Uuid>,
}

/// Paket soal sebagai sumber daya (F1-05, Q-065).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuestionPackageRef {
    pub id: Uuid,
    pub owner: UserId,
    pub shared_with: Vec<UserId>,
    pub subject_id: Option<Uuid>,
}

/// Akun pengguna sebagai sumber daya (buka kunci, kredensial, sesi siswa).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UserRef {
    pub id: UserId,
    pub class_id: Option<Uuid>,
    /// Ujian siswa saat ini, untuk aksi pengawasan atas akunnya (ADR-0034).
    pub exam: Option<UserExamRef>,
}

/// Ujian siswa saat ini beserta sesi dan ruangnya.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UserExamRef {
    pub id: Uuid,
    pub session_slot_id: Option<Uuid>,
    pub room_id: Option<Uuid>,
}

/// Sasaran sebuah action, satu varian per [`ResourceKind`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    /// Izin tanpa sumber daya tertentu.
    Tenant,
    Exam(ExamRef),
    /// Satu sesi atau satu ruang ujian, untuk menghitung [`ExamCoverage`] (ADR-0036).
    ExamPart(ExamPartRef),
    Participant(ParticipantRef),
    QuestionPackage(QuestionPackageRef),
    User(UserRef),
}

/// Sumber daya sebuah keputusan. `tenant` dibandingkan dengan tenant pelaku (ABAC-01).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resource {
    pub tenant: TenantId,
    pub target: Target,
}

impl Resource {
    pub fn tenant(tenant: TenantId) -> Self {
        Self {
            tenant,
            target: Target::Tenant,
        }
    }

    pub fn kind(&self) -> ResourceKind {
        match self.target {
            Target::Tenant => ResourceKind::Tenant,
            Target::Exam(_) | Target::ExamPart(_) => ResourceKind::Exam,
            Target::Participant(_) => ResourceKind::Participant,
            Target::QuestionPackage(_) => ResourceKind::QuestionPackage,
            Target::User(_) => ResourceKind::User,
        }
    }

    /// ID untuk log keputusan; `None` untuk [`Target::Tenant`].
    pub fn id(&self) -> Option<String> {
        match &self.target {
            Target::Tenant => None,
            Target::Exam(exam) => Some(exam.id.to_string()),
            Target::ExamPart(part) => Some(part.exam.id.to_string()),
            Target::Participant(participant) => Some(participant.id.to_string()),
            Target::QuestionPackage(package) => Some(package.id.to_string()),
            Target::User(user) => Some(user.id.to_string()),
        }
    }

    /// Referensi cakupan untuk `rbac_granted` (BE §9.3).
    pub fn scope_refs(&self) -> ScopeRefs {
        match &self.target {
            Target::Tenant => ScopeRefs::default(),
            Target::Exam(exam) => ScopeRefs {
                exam_id: Some(exam.id),
                class_id: exam.class_id,
                subject_id: exam.subject_id,
                ..ScopeRefs::default()
            },
            Target::ExamPart(part) => ScopeRefs {
                exam_id: Some(part.exam.id),
                session_slot_id: part.session_slot_id,
                room_id: part.room_id,
                class_id: part.exam.class_id,
                subject_id: part.exam.subject_id,
            },
            Target::Participant(p) => ScopeRefs {
                exam_id: Some(p.exam.id),
                session_slot_id: p.session_slot_id,
                room_id: p.room_id,
                class_id: p.class_id,
                subject_id: p.exam.subject_id,
            },
            Target::QuestionPackage(package) => ScopeRefs {
                subject_id: package.subject_id,
                ..ScopeRefs::default()
            },
            Target::User(user) => ScopeRefs {
                exam_id: user.exam.map(|exam| exam.id),
                session_slot_id: user.exam.and_then(|exam| exam.session_slot_id),
                room_id: user.exam.and_then(|exam| exam.room_id),
                class_id: user.class_id,
                subject_id: None,
            },
        }
    }
}

/// Satu izin yang diberikan sebuah penugasan aktif (BE §9.3 `grant_sources`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Grant {
    pub permission: String,
    /// Peran yang ditugaskan (peran asal).
    pub role: RoleId,
    pub scope: AssignmentScope,
    /// Peran asal adalah Operator atau di atasnya (ABAC-05).
    pub via_admin_branch: bool,
    /// Peran asal adalah Koordinator Kurikulum atau di atasnya (ABAC-02, ADR-0009).
    pub via_curriculum_branch: bool,
}

/// Izin efektif satu sesi, dihitung pada `epoch` tenant (BE §9.8).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EffectivePermissions {
    /// `tenants.authz_epoch` saat dihitung.
    pub epoch: i64,
    /// `sessions.authz_epoch` saat dihitung (Q-073).
    pub session_epoch: i64,
    /// Peran aktif sesi (BE §9.4): ditugaskan, sedang berlaku, dan aktif menurut
    /// [`domain::authz::activation::resolve`]. Grant hanya dari peran ini.
    pub roles: Vec<RoleId>,
    pub grants: Vec<Grant>,
    /// Batas masa berlaku penugasan berikutnya (mulai atau berakhir); hasil ini tidak boleh
    /// dipakai sesudahnya.
    pub valid_until: Option<OffsetDateTime>,
}

impl EffectivePermissions {
    /// Grant atas `permission` yang cakupannya mencakup `resource`.
    pub fn matching<'a>(
        &'a self,
        permission: &'a str,
        resource: &'a Resource,
    ) -> impl Iterator<Item = &'a Grant> + 'a {
        let refs = resource.scope_refs();
        self.grants
            .iter()
            .filter(move |grant| grant.permission == permission && grant.scope.covers(&refs))
    }
}

/// Hasil [`Authorizer::supervision`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Supervision {
    /// Izinnya berlaku tanpa ujian tertentu, yaitu bagi siswa yang tidak punya ujian hari itu.
    pub school: bool,
    /// Urut seperti `exams` yang ditanyakan; `None` bila ditolak.
    pub exams: Vec<Option<ExamCoverage>>,
}

/// Titik keputusan otorisasi (BE §9.6). Gagal tertutup: galat evaluasi menjadi penolakan.
pub trait Authorizer: Send + Sync {
    /// `Ok(())` bila diizinkan; selain itu `forbidden` (atau `tenant_suspended` bila ABAC-03 yang
    /// menolak, Q-066).
    fn authorize(
        &self,
        who: &Principal,
        action: Action,
        resource: &Resource,
    ) -> impl Future<Output = Result<(), AppError>> + Send;

    fn effective_permissions(
        &self,
        who: &Principal,
    ) -> impl Future<Output = Result<EffectivePermissions, AppError>> + Send;

    /// Bagian `exam` yang dicakup `action`: seluruhnya, atau sesi dan ruang yang ditugaskan kepada
    /// pelaku (ADR-0036). Galatnya sama dengan [`Authorizer::authorize`], dan dicatat sebagai satu
    /// keputusan. Bawaannya hanya mengenal ujian utuh.
    fn exam_coverage(
        &self,
        who: &Principal,
        action: Action,
        exam: &ExamRef,
    ) -> impl Future<Output = Result<ExamCoverage, AppError>> + Send {
        async move {
            let resource = Resource {
                tenant: who.tenant,
                target: Target::Exam(exam.clone()),
            };
            self.authorize(who, action, &resource).await?;
            Ok(ExamCoverage::Whole)
        }
    }

    /// [`Authorizer::exam_coverage`] beberapa ujian sekaligus tanpa log keputusan, untuk isi yang
    /// disaring sistem dan bukan diminta pengguna (ADR-0036). Bawaannya menolak semuanya.
    fn supervision(
        &self,
        _who: &Principal,
        _action: Action,
        exams: &[ExamRef],
    ) -> impl Future<Output = Result<Supervision, AppError>> + Send {
        let denied = Supervision {
            school: false,
            exams: vec![None; exams.len()],
        };
        async move { Ok(denied) }
    }
}

/// Satu titik keputusan (beserta cache PolicySet-nya) dipakai bersama beberapa kelompok rute.
impl<T: Authorizer> Authorizer for std::sync::Arc<T> {
    fn authorize(
        &self,
        who: &Principal,
        action: Action,
        resource: &Resource,
    ) -> impl Future<Output = Result<(), AppError>> + Send {
        T::authorize(self, who, action, resource)
    }

    fn effective_permissions(
        &self,
        who: &Principal,
    ) -> impl Future<Output = Result<EffectivePermissions, AppError>> + Send {
        T::effective_permissions(self, who)
    }

    fn exam_coverage(
        &self,
        who: &Principal,
        action: Action,
        exam: &ExamRef,
    ) -> impl Future<Output = Result<ExamCoverage, AppError>> + Send {
        T::exam_coverage(self, who, action, exam)
    }

    fn supervision(
        &self,
        who: &Principal,
        action: Action,
        exams: &[ExamRef],
    ) -> impl Future<Output = Result<Supervision, AppError>> + Send {
        T::supervision(self, who, action, exams)
    }
}

/// Pemeriksaan RBAC kasar deklarasi rute `.perm(x)` (BE §9.9, Q-079): lolos bila peran aktif sesi
/// punya grant `x` pada cakupan apa pun, tanpa Cedar dan tanpa atribut sumber daya. Penolakan
/// menjadi `forbidden` dengan `details.permission` dan dicatat di `authz_decision_logs`.
/// Pemeriksaan atribut dan kebijakan ABAC tetap di use case lewat [`Authorizer`].
pub trait RouteGuard: Send + Sync {
    fn permit_route(
        &self,
        who: &Principal,
        action: Action,
    ) -> impl Future<Output = Result<(), AppError>> + Send;
}

impl<T: RouteGuard> RouteGuard for std::sync::Arc<T> {
    fn permit_route(
        &self,
        who: &Principal,
        action: Action,
    ) -> impl Future<Output = Result<(), AppError>> + Send {
        T::permit_route(self, who, action)
    }
}

#[derive(Debug, thiserror::Error)]
#[error("galat penyimpanan otorisasi")]
pub struct AuthzPortError(#[source] pub Box<dyn StdError + Send + Sync>);

impl AuthzPortError {
    pub fn new(source: impl Into<Box<dyn StdError + Send + Sync>>) -> Self {
        Self(source.into())
    }
}

/// Hasil [`PolicyModeStore::set_mode`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SetModeOutcome {
    Updated,
    /// Mode sudah sama; tidak ada yang ditulis.
    Unchanged,
    /// `policy_id` bukan kebijakan yang dimuat.
    UnknownPolicy,
}

/// Mode kebijakan per tenant (`authz_policies`, BE §9.7).
pub trait PolicyModeStore: Send + Sync {
    /// Menulis mode, menaikkan `authz_epoch`, dan menulis `audit` (dengan `details` mode lama dan
    /// baru) dalam satu transaksi. Pemeriksaan kebijakan terkunci dilakukan use case.
    fn set_mode(
        &self,
        tenant: TenantId,
        policy_id: &str,
        mode: PolicyMode,
        audit: &AuditEntry,
    ) -> impl Future<Output = Result<SetModeOutcome, AuthzPortError>> + Send;
}

/// Satu peran yang ditugaskan dan sedang berlaku, beserta statusnya di sesi (Q-071).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionRole {
    pub id: RoleId,
    pub key: String,
    pub name: String,
    pub active: bool,
}

/// Peran sesi (`GET /auth/session/roles`, Q-071), urut prioritas (Q-072).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionRoles {
    pub roles: Vec<SessionRole>,
    pub role_switch_required: bool,
}

/// Hasil [`SessionRoleStore::set`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SetRolesOutcome {
    Updated(SessionRoles),
    /// Ada peran yang tidak ditugaskan kepada pengguna atau tidak sedang berlaku.
    InvalidRole,
    /// Kombinasi melanggar aturan DSD `constraint_id` (Q-075).
    Dsd {
        constraint_id: Uuid,
    },
    /// Sesi tidak ada.
    SessionNotFound,
}

/// Peran aktif sesi (BE §9.4, Q-071 s.d. Q-075).
pub trait SessionRoleStore: Send + Sync {
    fn resolve(
        &self,
        tenant: TenantId,
        user: UserId,
        session: SessionId,
    ) -> impl Future<Output = Result<SessionRoles, AuthzPortError>> + Send;

    /// Dalam satu transaksi yang mengunci sesi: memeriksa `roles` (berlaku dan lolos DSD),
    /// menyimpan pilihan untuk setiap peran yang berlaku (`active` = ada di `roles`), menaikkan
    /// `sessions.authz_epoch`, dan menulis `audit` dengan peran aktif lama dan baru di `details`.
    fn set(
        &self,
        tenant: TenantId,
        user: UserId,
        session: SessionId,
        roles: &BTreeSet<RoleId>,
        audit: &AuditEntry,
    ) -> impl Future<Output = Result<SetRolesOutcome, AuthzPortError>> + Send;

    /// Akun pemilik sesi untuk `GET /auth/me`; `None` bila tidak ada.
    fn account(
        &self,
        tenant: TenantId,
        user: UserId,
    ) -> impl Future<Output = Result<Option<Account>, AuthzPortError>> + Send;

    /// Peran Support tenant (Q-101), satu-satunya peran aktif sesi impersonasi; `None` bila
    /// belum di-seed.
    fn support_role(
        &self,
        tenant: TenantId,
    ) -> impl Future<Output = Result<Option<SessionRole>, AuthzPortError>> + Send;
}

/// Data untuk job `assignment_expiry` (BE §12, Q-047).
pub trait AuthzEpochs: Send + Sync {
    /// Tenant yang belum diakhiri.
    fn tenants(&self) -> impl Future<Output = Result<Vec<TenantId>, AuthzPortError>> + Send;

    /// Menaikkan `authz_epoch` tenant bila ada penugasan yang mulai atau berakhir dalam
    /// `(since, now]`. `true` bila epoch dinaikkan.
    fn bump_if_assignments_changed(
        &self,
        tenant: TenantId,
        since: OffsetDateTime,
    ) -> impl Future<Output = Result<bool, AuthzPortError>> + Send;
}
