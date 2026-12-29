//! Paket soal (PRD QB-01, QB-02, QB-15, ABAC-02; Q-125 opsi a).
//!
//! - **Lihat:** semua paket bila grant `questions:view` pelaku berasal dari cabang kurikulum
//!   (Koordinator Kurikulum, Operator, Admin Sekolah; ADR-0009); selain itu hanya paket miliknya atau
//!   yang dibagikan kepadanya. Paket yang tidak terlihat dijawab `not_found`.
//! - **Ubah, hapus, atur berbagi:** `questions:update` / `questions:delete` pada paket lewat
//!   [`Authorizer`], sehingga ABAC-02 hanya meloloskan pemilik dan cabang kurikulum. Berbagi tidak
//!   memberi hak mengubah: atribut Cedar `shared_with` selalu kosong.
//! - **Buat dan salin:** `questions:create` pada tenant (Q-117); salinan menjadi milik penyalin
//!   dengan kode baru, beserta soalnya (Q-126). Guru yang bukan pemilik hanya boleh menyalin paket
//!   yang dibagikan dengan mode `copy`.

use std::collections::HashSet;

use domain::audit::{Actor, AuditAction};
use domain::authz::catalog::perm;
use domain::identity::UserId;
use domain::master::{ExamTypeId, SubjectId};
use domain::question_bank::{
    MAX_PACKAGE_NAME_CHARS, PackageGrade, PackageName, QuestionPackageId, ShareMode,
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use shared::error::{AppError, DenyReason};
use shared::pagination::{Page, decode_cursor, page_limit};
use uuid::Uuid;

use crate::master::{Fields, field};
use crate::ports::audit::AuditEntry;
use crate::ports::authz::{Action, Authorizer, Principal, QuestionPackageRef, Resource, Target};
use crate::ports::question_packages::{
    CreatePackageOutcome, NewPackage, PackageDeleted, PackageQuery, PackageShare, QuestionPackage,
    QuestionPackagePortError, QuestionPackageStore, RecipientQuery, ShareRecipient,
};
use crate::ports::staff::StaffKey;

impl From<QuestionPackagePortError> for AppError {
    fn from(err: QuestionPackagePortError) -> Self {
        AppError::internal(err)
    }
}

/// Nama entitas di galat `not_found`.
const ENTITY: &str = "question_package";

/// `resource_type` entri audit.
const RESOURCE_TYPE: &str = "question_package";

/// Saringan `GET /admin/question-packages`, belum divalidasi.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ListPackagesInput {
    pub q: Option<String>,
    pub cursor: Option<String>,
    pub limit: Option<u32>,
}

/// Body `POST /admin/question-packages`; field yang tidak dikirim berupa string kosong.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CreatePackageInput {
    pub name: String,
    pub subject_id: String,
    /// `None` = tidak dikirim.
    pub grade_level: Option<i64>,
    pub exam_type_id: String,
}

/// Body `PATCH /admin/question-packages/{id}`; `None` = tidak diubah.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UpdatePackageInput {
    pub name: Option<String>,
}

/// Satu entri body `PUT /admin/question-packages/{id}/shares`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ShareInput {
    pub user_id: String,
    pub mode: String,
}

/// Halaman `GET /admin/question-packages/{id}/share-recipients`, belum divalidasi.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ListRecipientsInput {
    pub cursor: Option<String>,
    pub limit: Option<u32>,
}

/// Kunci cursor daftar penerima ([`StaffKey`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct RecipientCursor {
    name: Option<String>,
    username: String,
}

/// Kunci cursor daftar paket: kode, yang unik per tenant.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct PackageCursor {
    code: String,
}

impl Fields {
    fn package_name(&mut self, text: &str) -> Option<PackageName> {
        if text.trim().is_empty() {
            self.push("name", "required");
            return None;
        }
        let name = PackageName::parse(text).ok();
        if name.is_none() {
            self.push("name", "invalid");
        }
        name
    }

    fn uuid(&mut self, field: &str, text: &str) -> Option<Uuid> {
        if text.trim().is_empty() {
            self.push(field, "required");
            return None;
        }
        let id = Uuid::parse_str(text.trim()).ok();
        if id.is_none() {
            self.push(field, "invalid");
        }
        id
    }

    /// Tingkat yang termasuk `allowed` (PRD 4.6).
    fn package_grade(&mut self, value: i64, allowed: &[u8]) -> Option<PackageGrade> {
        let grade = u8::try_from(value)
            .ok()
            .filter(|level| allowed.contains(level))
            .and_then(|level| PackageGrade::new(level).ok());
        if grade.is_none() {
            self.push("grade_level", "invalid");
        }
        grade
    }
}

fn audit(who: &Principal, action: AuditAction, id: QuestionPackageId) -> AuditEntry {
    let mut entry = AuditEntry::new(Actor::User(who.user), action, Some(who.client_ip));
    entry.resource_type = Some(RESOURCE_TYPE.to_owned());
    entry.resource_id = Some(id.to_string());
    entry
}

fn forbidden(permission: &str) -> AppError {
    AppError::Forbidden {
        reason: DenyReason::Forbidden,
        details: json!({ "permission": permission }),
    }
}

/// Sumber daya Cedar paket: pemilik saja, karena berbagi tidak memberi hak mengubah (Q-125).
fn resource(who: &Principal, package: &QuestionPackage) -> Resource {
    Resource {
        tenant: who.tenant,
        target: Target::QuestionPackage(QuestionPackageRef {
            id: package.id.as_uuid(),
            owner: package.owner_id,
            shared_with: Vec::new(),
            subject_id: Some(package.subject_id.as_uuid()),
        }),
    }
}

/// Kelola paket soal tenant.
#[derive(Clone)]
pub struct ManagePackages<S, A> {
    store: S,
    pub(crate) authorizer: A,
}

impl<S, A> ManagePackages<S, A>
where
    S: QuestionPackageStore,
    A: Authorizer,
{
    pub fn new(store: S, authorizer: A) -> Self {
        Self { store, authorizer }
    }

    /// `None` = pelaku melihat semua paket; `Some(user)` = hanya miliknya atau yang dibagikan
    /// kepadanya. Tanpa grant `questions:view` sama sekali ditolak.
    async fn viewer(&self, who: &Principal) -> Result<Option<UserId>, AppError> {
        let effective = self.authorizer.effective_permissions(who).await?;
        let mut grants = effective
            .grants
            .iter()
            .filter(|grant| grant.permission == perm::QUESTIONS_VIEW.key)
            .peekable();
        if grants.peek().is_none() {
            return Err(forbidden(perm::QUESTIONS_VIEW.key));
        }
        Ok(if grants.any(|grant| grant.via_curriculum_branch) {
            None
        } else {
            Some(who.user)
        })
    }

    /// Paket yang belum dihapus dan terlihat oleh pelaku, beserta cakupan lihatnya.
    pub(crate) async fn visible(
        &self,
        who: &Principal,
        id: QuestionPackageId,
    ) -> Result<(QuestionPackage, Option<UserId>), AppError> {
        let viewer = self.viewer(who).await?;
        let package = self
            .store
            .find(who.tenant, id)
            .await?
            .filter(|package| viewer.is_none_or(|user| package.visible_to(user)))
            .ok_or(AppError::not_found(ENTITY))?;
        Ok((package, viewer))
    }

    /// Apakah paket itu terlihat oleh pelaku di bank soal (ADR-0027). Bukan keputusan izin,
    /// sehingga jawaban `false` tidak tercatat sebagai akses yang ditolak.
    pub(crate) async fn is_visible(
        &self,
        who: &Principal,
        id: QuestionPackageId,
    ) -> Result<bool, AppError> {
        match self.visible(who, id).await {
            Ok(_) => Ok(true),
            Err(AppError::Forbidden { .. } | AppError::NotFound { .. }) => Ok(false),
            Err(error) => Err(error),
        }
    }

    /// Paket terlihat yang boleh dikenai `action` (ABAC-02 untuk ubah dan hapus).
    pub(crate) async fn permitted(
        &self,
        who: &Principal,
        id: QuestionPackageId,
        action: Action,
    ) -> Result<(QuestionPackage, Option<UserId>), AppError> {
        let (package, viewer) = self.visible(who, id).await?;
        self.authorizer
            .authorize(who, action, &resource(who, &package))
            .await?;
        Ok((package, viewer))
    }

    async fn insert(
        &self,
        who: &Principal,
        package: NewPackage,
        entry: AuditEntry,
    ) -> Result<QuestionPackage, AppError> {
        match self.store.create(who.tenant, &package, &entry).await? {
            CreatePackageOutcome::Created(package) => Ok(*package),
            CreatePackageOutcome::Missing { subject, exam_type } => {
                let mut fields = Fields::default();
                if subject {
                    fields.push("subject_id", "invalid");
                }
                if exam_type {
                    fields.push("exam_type_id", "invalid");
                }
                fields.finish()?;
                Err(AppError::internal("paket gagal dibuat tanpa alasan"))
            }
        }
    }

    /// Satu halaman paket yang terlihat oleh pelaku, urut kode.
    pub async fn list(
        &self,
        who: &Principal,
        input: ListPackagesInput,
    ) -> Result<Page<QuestionPackage>, AppError> {
        let viewer = self.viewer(who).await?;
        let mut fields = Fields::default();
        let search = input
            .q
            .as_deref()
            .map(str::trim)
            .filter(|q| !q.is_empty())
            .map(str::to_owned);
        if search
            .as_ref()
            .is_some_and(|q| q.chars().count() > MAX_PACKAGE_NAME_CHARS)
        {
            fields.push("q", "invalid");
        }
        let after = match input.cursor.as_deref() {
            None => Some(None),
            Some(cursor) => match decode_cursor::<PackageCursor>(cursor) {
                Some(cursor) => Some(Some(cursor.code)),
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
            return Err(AppError::internal("saringan paket tidak lengkap"));
        };
        let query = PackageQuery {
            viewer,
            search,
            after,
            fetch: limit.saturating_add(1),
        };
        let rows = self.store.list(who.tenant, &query).await?;
        Ok(Page::from_rows(rows, limit, |package| PackageCursor {
            code: package.code.clone(),
        }))
    }

    /// Satu paket yang terlihat oleh pelaku.
    pub async fn get(
        &self,
        who: &Principal,
        id: QuestionPackageId,
    ) -> Result<QuestionPackage, AppError> {
        let (package, _) = self.permitted(who, id, perm::QUESTIONS_VIEW).await?;
        Ok(package)
    }

    /// Paket baru milik pelaku dengan kode `MAPEL-TINGKAT-JENIS-NNN`.
    pub async fn create(
        &self,
        who: &Principal,
        input: CreatePackageInput,
    ) -> Result<QuestionPackage, AppError> {
        self.authorizer
            .authorize(who, perm::QUESTIONS_CREATE, &Resource::tenant(who.tenant))
            .await?;
        let mut fields = Fields::default();
        let name = fields.package_name(&input.name);
        let subject_id = fields.uuid("subject_id", &input.subject_id);
        let grade = match input.grade_level {
            Some(value) => {
                let allowed = self.store.grade_levels(who.tenant).await?;
                fields.package_grade(value, &allowed)
            }
            None => {
                fields.push("grade_level", "required");
                None
            }
        };
        let exam_type_id = fields.uuid("exam_type_id", &input.exam_type_id);
        fields.finish()?;
        let (Some(name), Some(subject_id), Some(grade), Some(exam_type_id)) =
            (name, subject_id, grade, exam_type_id)
        else {
            return Err(AppError::internal("masukan paket tidak lengkap"));
        };
        let id = QuestionPackageId::from_uuid(Uuid::now_v7());
        let package = NewPackage {
            id,
            name,
            subject_id: SubjectId::from_uuid(subject_id),
            grade,
            exam_type_id: ExamTypeId::from_uuid(exam_type_id),
            owner_id: who.user,
            copy_from: None,
        };
        let entry = audit(who, AuditAction::QuestionPackageCreate, id);
        self.insert(who, package, entry).await
    }

    /// Mengganti nama paket; mapel, tingkat, dan jenis tidak dapat diubah (Q-125).
    pub async fn update(
        &self,
        who: &Principal,
        id: QuestionPackageId,
        input: UpdatePackageInput,
    ) -> Result<QuestionPackage, AppError> {
        let (package, _) = self.permitted(who, id, perm::QUESTIONS_UPDATE).await?;
        let Some(text) = input.name else {
            return Ok(package);
        };
        let mut fields = Fields::default();
        let name = fields.package_name(&text);
        fields.finish()?;
        let Some(name) = name else {
            return Err(AppError::internal("nama paket tidak lengkap"));
        };
        let entry = audit(who, AuditAction::QuestionPackageUpdate, id);
        self.store
            .rename(who.tenant, id, &name, &entry)
            .await?
            .ok_or(AppError::not_found(ENTITY))
    }

    /// Soft delete (BE §10.5).
    pub async fn delete(&self, who: &Principal, id: QuestionPackageId) -> Result<(), AppError> {
        self.permitted(who, id, perm::QUESTIONS_DELETE).await?;
        let entry = audit(who, AuditAction::QuestionPackageDelete, id);
        match self.store.delete(who.tenant, id, &entry).await? {
            PackageDeleted::Deleted => Ok(()),
            PackageDeleted::NotFound => Err(AppError::not_found(ENTITY)),
            PackageDeleted::InUse => Err(field("id", "in_use")),
        }
    }

    /// Satu halaman guru yang dapat menerima paket ini (ADR-0020): tepat yang diterima
    /// [`Self::set_shares`], bagi yang boleh mengatur berbaginya.
    pub async fn recipients(
        &self,
        who: &Principal,
        id: QuestionPackageId,
        input: ListRecipientsInput,
    ) -> Result<Page<ShareRecipient>, AppError> {
        let (package, _) = self.permitted(who, id, perm::QUESTIONS_UPDATE).await?;
        let mut fields = Fields::default();
        let after = input.cursor.as_deref().and_then(|cursor| {
            let key = decode_cursor::<RecipientCursor>(cursor);
            if key.is_none() {
                fields.push("cursor", "invalid");
            }
            key
        });
        let limit = page_limit(input.limit);
        if limit.is_none() {
            fields.push("limit", "invalid");
        }
        fields.finish()?;
        let limit = limit.ok_or_else(|| AppError::internal("limit penerima tidak lengkap"))?;
        let query = RecipientQuery {
            owner: package.owner_id,
            after: after.map(|cursor| StaffKey {
                name: cursor.name,
                username: cursor.username,
            }),
            fetch: limit.saturating_add(1),
        };
        let rows = self.store.list_recipients(who.tenant, &query).await?;
        Ok(Page::from_rows(rows, limit, |recipient| RecipientCursor {
            name: recipient.name.clone(),
            username: recipient.username.clone(),
        }))
    }

    /// Mengganti seluruh daftar berbagi (QB-15). Penerima: guru aktif tenant, bukan pemilik, satu
    /// entri per orang.
    pub async fn set_shares(
        &self,
        who: &Principal,
        id: QuestionPackageId,
        input: Vec<ShareInput>,
    ) -> Result<QuestionPackage, AppError> {
        let (package, _) = self.permitted(who, id, perm::QUESTIONS_UPDATE).await?;
        // Penerima yang sah dicari lebih dulu agar galat tersusun menurut urutan `shares`.
        let candidates: Vec<UserId> = input
            .iter()
            .filter_map(|share| Uuid::parse_str(share.user_id.trim()).ok())
            .map(UserId::from_uuid)
            .collect();
        let eligible: HashSet<UserId> = if candidates.is_empty() {
            HashSet::new()
        } else {
            self.store
                .eligible_recipients(who.tenant, &candidates)
                .await?
                .into_iter()
                .collect()
        };
        let mut fields = Fields::default();
        let mut seen = HashSet::new();
        let mut shares = Vec::with_capacity(input.len());
        for (at, share) in input.iter().enumerate() {
            let field = format!("shares[{at}].user_id");
            let user = match fields.uuid(&field, &share.user_id).map(UserId::from_uuid) {
                Some(user)
                    if user == package.owner_id
                        || !eligible.contains(&user)
                        || !seen.insert(user) =>
                {
                    fields.push(&field, "invalid");
                    None
                }
                other => other,
            };
            let mode = ShareMode::parse(share.mode.trim()).ok();
            if mode.is_none() {
                fields.push(&format!("shares[{at}].mode"), "invalid");
            }
            if let (Some(user_id), Some(mode)) = (user, mode) {
                shares.push(PackageShare { user_id, mode });
            }
        }
        fields.finish()?;
        let mut entry = audit(who, AuditAction::QuestionPackageShare, id);
        entry
            .details
            .insert("recipients".to_owned(), json!(shares.len()));
        self.store
            .replace_shares(who.tenant, id, &shares, who.user, &entry)
            .await?
            .ok_or(AppError::not_found(ENTITY))
    }

    /// Salinan paket milik pelaku dengan mapel, tingkat, jenis, dan nama yang sama serta kode baru,
    /// beserta soalnya (Q-126); wacana menyusul di F1-05.3.
    pub async fn copy(
        &self,
        who: &Principal,
        id: QuestionPackageId,
    ) -> Result<QuestionPackage, AppError> {
        self.authorizer
            .authorize(who, perm::QUESTIONS_CREATE, &Resource::tenant(who.tenant))
            .await?;
        let (source, viewer) = self.visible(who, id).await?;
        let may_copy = viewer.is_none()
            || source.owner_id == who.user
            || source
                .share_of(who.user)
                .is_some_and(ShareMode::allows_copy);
        if !may_copy {
            return Err(forbidden(perm::QUESTIONS_CREATE.key));
        }
        let grade = PackageGrade::new(source.grade_level).map_err(AppError::internal)?;
        let name = PackageName::parse(&source.name).map_err(AppError::internal)?;
        let copy_id = QuestionPackageId::from_uuid(Uuid::now_v7());
        let package = NewPackage {
            id: copy_id,
            name,
            subject_id: source.subject_id,
            grade,
            exam_type_id: source.exam_type_id,
            owner_id: who.user,
            copy_from: Some(source.id),
        };
        let mut entry = audit(who, AuditAction::QuestionPackageCopy, copy_id);
        entry
            .details
            .insert("source_id".to_owned(), json!(source.id.to_string()));
        self.insert(who, package, entry).await
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::net::{IpAddr, Ipv4Addr};
    use std::sync::Mutex;

    use domain::authz::RoleId;
    use domain::authz::constraints::AssignmentScope;
    use domain::identity::SessionId;
    use domain::tenant::TenantId;
    use shared::error::ErrorCode;
    use time::OffsetDateTime;

    use super::*;
    use crate::ports::authz::{EffectivePermissions, Grant};

    pub(crate) const TENANT: TenantId = TenantId::from_uuid(Uuid::from_u128(1));
    pub(crate) const GURU: UserId = UserId::from_uuid(Uuid::from_u128(2));
    pub(crate) const OTHER: UserId = UserId::from_uuid(Uuid::from_u128(3));
    pub(crate) const FRIEND: UserId = UserId::from_uuid(Uuid::from_u128(4));
    pub(crate) const PACKAGE: QuestionPackageId = QuestionPackageId::from_uuid(Uuid::from_u128(9));
    const SUBJECT: Uuid = Uuid::from_u128(11);
    const EXAM_TYPE: Uuid = Uuid::from_u128(12);

    pub(crate) fn principal(user: UserId) -> Principal {
        Principal {
            tenant: TENANT,
            user,
            session: SessionId::from_uuid(Uuid::from_u128(5)),
            impersonating: false,
            client_ip: IpAddr::V4(Ipv4Addr::LOCALHOST),
        }
    }

    pub(crate) fn package(owner: UserId, shares: Vec<PackageShare>) -> QuestionPackage {
        QuestionPackage {
            locked: false,
            id: PACKAGE,
            code: "BING-X-PSAT-001".to_owned(),
            name: "PSAT Bahasa Inggris".to_owned(),
            subject_id: SubjectId::from_uuid(SUBJECT),
            grade_level: 10,
            exam_type_id: ExamTypeId::from_uuid(EXAM_TYPE),
            owner_id: owner,
            owner_username: "guru".to_owned(),
            owner_name: Some("Bu Guru".to_owned()),
            shares,
            created_at: OffsetDateTime::UNIX_EPOCH,
            updated_at: OffsetDateTime::UNIX_EPOCH,
        }
    }

    /// `allow`: izin yang lolos `authorize`; `curriculum`: grant `questions:view` dari cabang
    /// kurikulum; `stored`: paket yang ada di store.
    #[derive(Default)]
    pub(crate) struct Fake {
        pub(crate) allow: Vec<&'static str>,
        pub(crate) view: bool,
        pub(crate) curriculum: bool,
        pub(crate) stored: Option<QuestionPackage>,
        missing: Option<(bool, bool)>,
        eligible: Vec<UserId>,
        recipient_queries: Mutex<Vec<RecipientQuery>>,
        pub(crate) authorized: Mutex<Vec<(&'static str, Option<UserId>)>>,
        queries: Mutex<Vec<PackageQuery>>,
        pub(crate) created: Mutex<Vec<(NewPackage, AuditEntry)>>,
        renamed: Mutex<Vec<String>>,
        shares: Mutex<Vec<Vec<PackageShare>>>,
        audits: Mutex<Vec<AuditEntry>>,
    }

    impl Authorizer for &Fake {
        async fn authorize(
            &self,
            _: &Principal,
            action: Action,
            resource: &Resource,
        ) -> Result<(), AppError> {
            let owner = match &resource.target {
                Target::QuestionPackage(package) => {
                    assert!(
                        package.shared_with.is_empty(),
                        "berbagi tidak memberi hak ubah"
                    );
                    Some(package.owner)
                }
                _ => None,
            };
            self.authorized.lock().unwrap().push((action.key, owner));
            if self.allow.contains(&action.key) {
                Ok(())
            } else {
                Err(forbidden(action.key))
            }
        }

        async fn effective_permissions(
            &self,
            _: &Principal,
        ) -> Result<EffectivePermissions, AppError> {
            let grants = if self.view {
                vec![Grant {
                    permission: "questions:view".to_owned(),
                    role: RoleId::from_uuid(Uuid::from_u128(10)),
                    scope: AssignmentScope::Tenant,
                    via_admin_branch: false,
                    via_curriculum_branch: self.curriculum,
                }]
            } else {
                Vec::new()
            };
            Ok(EffectivePermissions {
                epoch: 1,
                session_epoch: 1,
                roles: Vec::new(),
                grants,
                valid_until: None,
            })
        }
    }

    impl QuestionPackageStore for &Fake {
        async fn grade_levels(&self, _: TenantId) -> Result<Vec<u8>, QuestionPackagePortError> {
            Ok(vec![10, 11, 12])
        }

        async fn list(
            &self,
            _: TenantId,
            query: &PackageQuery,
        ) -> Result<Vec<QuestionPackage>, QuestionPackagePortError> {
            self.queries.lock().unwrap().push(query.clone());
            Ok(self.stored.clone().into_iter().collect())
        }

        async fn find(
            &self,
            _: TenantId,
            _: QuestionPackageId,
        ) -> Result<Option<QuestionPackage>, QuestionPackagePortError> {
            Ok(self.stored.clone())
        }

        async fn create(
            &self,
            _: TenantId,
            new: &NewPackage,
            audit: &AuditEntry,
        ) -> Result<CreatePackageOutcome, QuestionPackagePortError> {
            self.created
                .lock()
                .unwrap()
                .push((new.clone(), audit.clone()));
            if let Some((subject, exam_type)) = self.missing {
                return Ok(CreatePackageOutcome::Missing { subject, exam_type });
            }
            let mut created = package(new.owner_id, Vec::new());
            created.id = new.id;
            created.name = new.name.as_str().to_owned();
            Ok(CreatePackageOutcome::Created(Box::new(created)))
        }

        async fn rename(
            &self,
            _: TenantId,
            _: QuestionPackageId,
            name: &PackageName,
            audit: &AuditEntry,
        ) -> Result<Option<QuestionPackage>, QuestionPackagePortError> {
            self.renamed.lock().unwrap().push(name.as_str().to_owned());
            self.audits.lock().unwrap().push(audit.clone());
            Ok(self.stored.clone())
        }

        async fn delete(
            &self,
            _: TenantId,
            _: QuestionPackageId,
            audit: &AuditEntry,
        ) -> Result<PackageDeleted, QuestionPackagePortError> {
            self.audits.lock().unwrap().push(audit.clone());
            Ok(PackageDeleted::Deleted)
        }

        async fn eligible_recipients(
            &self,
            _: TenantId,
            users: &[UserId],
        ) -> Result<Vec<UserId>, QuestionPackagePortError> {
            Ok(users
                .iter()
                .copied()
                .filter(|user| self.eligible.contains(user))
                .collect())
        }

        async fn list_recipients(
            &self,
            _: TenantId,
            query: &RecipientQuery,
        ) -> Result<Vec<ShareRecipient>, QuestionPackagePortError> {
            self.recipient_queries.lock().unwrap().push(query.clone());
            Ok(self
                .eligible
                .iter()
                .map(|user| ShareRecipient {
                    user_id: *user,
                    name: Some("Bu Teman".to_owned()),
                    username: "teman".to_owned(),
                })
                .collect())
        }

        async fn replace_shares(
            &self,
            _: TenantId,
            _: QuestionPackageId,
            shares: &[PackageShare],
            _: UserId,
            audit: &AuditEntry,
        ) -> Result<Option<QuestionPackage>, QuestionPackagePortError> {
            self.shares.lock().unwrap().push(shares.to_vec());
            self.audits.lock().unwrap().push(audit.clone());
            Ok(self.stored.clone())
        }
    }

    pub(crate) fn guru(stored: Option<QuestionPackage>) -> Fake {
        Fake {
            allow: vec![
                "questions:view",
                "questions:create",
                "questions:update",
                "questions:delete",
            ],
            view: true,
            stored,
            ..Fake::default()
        }
    }

    pub(crate) fn fields(err: &AppError) -> Vec<(String, String)> {
        assert_eq!(err.code(), ErrorCode::ValidationFailed, "{err:?}");
        match err {
            AppError::Validation { fields, .. } => fields
                .iter()
                .map(|f| (f.field.clone(), f.code.clone()))
                .collect(),
            _ => Vec::new(),
        }
    }

    pub(crate) fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
        list.iter()
            .map(|(f, c)| ((*f).to_owned(), (*c).to_owned()))
            .collect()
    }

    fn share(user: UserId, mode: ShareMode) -> PackageShare {
        PackageShare {
            user_id: user,
            mode,
        }
    }

    #[tokio::test]
    async fn guru_hanya_melihat_miliknya_atau_yang_dibagikan() {
        let fake = guru(Some(package(OTHER, Vec::new())));
        let uc = ManagePackages::new(&fake, &fake);
        let err = uc.get(&principal(GURU), PACKAGE).await.unwrap_err();
        assert_eq!(err.code(), ErrorCode::NotFound);

        let fake = guru(Some(package(OTHER, vec![share(GURU, ShareMode::View)])));
        let uc = ManagePackages::new(&fake, &fake);
        assert_eq!(uc.get(&principal(GURU), PACKAGE).await.unwrap().id, PACKAGE);

        uc.list(&principal(GURU), ListPackagesInput::default())
            .await
            .unwrap();
        assert_eq!(fake.queries.lock().unwrap()[0].viewer, Some(GURU));
    }

    #[tokio::test]
    async fn cabang_kurikulum_melihat_semua_dan_tanpa_izin_lihat_ditolak() {
        let mut fake = guru(Some(package(OTHER, Vec::new())));
        fake.curriculum = true;
        let uc = ManagePackages::new(&fake, &fake);
        assert_eq!(uc.get(&principal(GURU), PACKAGE).await.unwrap().id, PACKAGE);
        uc.list(&principal(GURU), ListPackagesInput::default())
            .await
            .unwrap();
        assert_eq!(fake.queries.lock().unwrap()[0].viewer, None);

        let fake = Fake::default();
        let uc = ManagePackages::new(&fake, &fake);
        let err = uc
            .list(&principal(GURU), ListPackagesInput::default())
            .await
            .unwrap_err();
        assert_eq!(err.code(), ErrorCode::Forbidden);
    }

    #[tokio::test]
    async fn daftar_memvalidasi_cursor_limit_dan_q() {
        let fake = guru(None);
        let uc = ManagePackages::new(&fake, &fake);
        let input = ListPackagesInput {
            q: Some("x".repeat(201)),
            cursor: Some("zz".to_owned()),
            limit: Some(0),
        };
        let err = uc.list(&principal(GURU), input).await.unwrap_err();
        assert_eq!(
            fields(&err),
            pairs(&[
                ("q", "invalid"),
                ("cursor", "invalid"),
                ("limit", "invalid")
            ])
        );
    }

    #[tokio::test]
    async fn buat_memvalidasi_semua_field_lalu_menyimpan_milik_pelaku() {
        let fake = guru(None);
        let uc = ManagePackages::new(&fake, &fake);
        let err = uc
            .create(&principal(GURU), CreatePackageInput::default())
            .await
            .unwrap_err();
        assert_eq!(
            fields(&err),
            pairs(&[
                ("name", "required"),
                ("subject_id", "required"),
                ("grade_level", "required"),
                ("exam_type_id", "required"),
            ])
        );
        let input = CreatePackageInput {
            name: " PSAT ".to_owned(),
            subject_id: "bukan-uuid".to_owned(),
            grade_level: Some(7),
            exam_type_id: EXAM_TYPE.to_string(),
        };
        let err = uc.create(&principal(GURU), input).await.unwrap_err();
        assert_eq!(
            fields(&err),
            pairs(&[("subject_id", "invalid"), ("grade_level", "invalid")])
        );

        let input = CreatePackageInput {
            name: " PSAT ".to_owned(),
            subject_id: SUBJECT.to_string(),
            grade_level: Some(10),
            exam_type_id: EXAM_TYPE.to_string(),
        };
        let created = uc.create(&principal(GURU), input).await.unwrap();
        assert_eq!(created.owner_id, GURU);
        let (new, audit) = fake.created.lock().unwrap()[0].clone();
        assert_eq!(new.name.as_str(), "PSAT");
        assert_eq!(new.grade.get(), 10);
        assert_eq!(audit.action, AuditAction::QuestionPackageCreate);
        assert_eq!(audit.resource_id, Some(new.id.to_string()));
        // Izin dicek pada tenant di setiap percobaan, sebelum masukan diperiksa.
        assert_eq!(
            fake.authorized.lock().unwrap().as_slice(),
            [("questions:create", None); 3]
        );
    }

    #[tokio::test]
    async fn mapel_atau_jenis_yang_hilang_menjadi_invalid() {
        let mut fake = guru(None);
        fake.missing = Some((true, true));
        let uc = ManagePackages::new(&fake, &fake);
        let input = CreatePackageInput {
            name: "PSAT".to_owned(),
            subject_id: SUBJECT.to_string(),
            grade_level: Some(10),
            exam_type_id: EXAM_TYPE.to_string(),
        };
        let err = uc.create(&principal(GURU), input).await.unwrap_err();
        assert_eq!(
            fields(&err),
            pairs(&[("subject_id", "invalid"), ("exam_type_id", "invalid")])
        );
    }

    #[tokio::test]
    async fn ubah_dan_hapus_lewat_authorizer_pada_paket() {
        let fake = guru(Some(package(GURU, Vec::new())));
        let uc = ManagePackages::new(&fake, &fake);
        let input = UpdatePackageInput {
            name: Some("  Baru ".to_owned()),
        };
        uc.update(&principal(GURU), PACKAGE, input).await.unwrap();
        uc.delete(&principal(GURU), PACKAGE).await.unwrap();
        assert_eq!(fake.renamed.lock().unwrap().as_slice(), ["Baru"]);
        assert_eq!(
            fake.authorized.lock().unwrap().as_slice(),
            [
                ("questions:update", Some(GURU)),
                ("questions:delete", Some(GURU))
            ]
        );
        let actions: Vec<_> = fake
            .audits
            .lock()
            .unwrap()
            .iter()
            .map(|a| a.action)
            .collect();
        assert_eq!(
            actions,
            [
                AuditAction::QuestionPackageUpdate,
                AuditAction::QuestionPackageDelete
            ]
        );
    }

    #[tokio::test]
    async fn penerima_berbagi_tidak_dapat_mengubah() {
        let mut fake = guru(Some(package(OTHER, vec![share(GURU, ShareMode::Copy)])));
        fake.allow = vec!["questions:view", "questions:create"];
        let uc = ManagePackages::new(&fake, &fake);
        let input = UpdatePackageInput {
            name: Some("Baru".to_owned()),
        };
        let err = uc
            .update(&principal(GURU), PACKAGE, input)
            .await
            .unwrap_err();
        assert_eq!(err.code(), ErrorCode::Forbidden);
        assert!(fake.renamed.lock().unwrap().is_empty());
        // Paket yang tidak terlihat dijawab not_found sebelum izin dinilai.
        let fake = guru(Some(package(OTHER, Vec::new())));
        let uc = ManagePackages::new(&fake, &fake);
        let err = uc.delete(&principal(GURU), PACKAGE).await.unwrap_err();
        assert_eq!(err.code(), ErrorCode::NotFound);
        assert!(fake.authorized.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn berbagi_menolak_penerima_tidak_sah() {
        let mut fake = guru(Some(package(GURU, Vec::new())));
        fake.eligible = vec![FRIEND];
        let uc = ManagePackages::new(&fake, &fake);
        let input = vec![
            ShareInput {
                user_id: FRIEND.to_string(),
                mode: "copy".to_owned(),
            },
            ShareInput {
                user_id: FRIEND.to_string(),
                mode: "view".to_owned(),
            },
            ShareInput {
                user_id: GURU.to_string(),
                mode: "view".to_owned(),
            },
            ShareInput {
                user_id: OTHER.to_string(),
                mode: "edit".to_owned(),
            },
        ];
        let err = uc
            .set_shares(&principal(GURU), PACKAGE, input)
            .await
            .unwrap_err();
        assert_eq!(
            fields(&err),
            pairs(&[
                ("shares[1].user_id", "invalid"),
                ("shares[2].user_id", "invalid"),
                ("shares[3].user_id", "invalid"),
                ("shares[3].mode", "invalid"),
            ])
        );
        let input = vec![ShareInput {
            user_id: FRIEND.to_string(),
            mode: "copy".to_owned(),
        }];
        uc.set_shares(&principal(GURU), PACKAGE, input)
            .await
            .unwrap();
        assert_eq!(
            fake.shares.lock().unwrap().as_slice(),
            [vec![share(FRIEND, ShareMode::Copy)]]
        );
        let audit = fake.audits.lock().unwrap()[0].clone();
        assert_eq!(audit.action, AuditAction::QuestionPackageShare);
        assert_eq!(audit.details.get("recipients"), Some(&json!(1)));
    }

    #[tokio::test]
    async fn daftar_penerima_hanya_untuk_yang_boleh_mengatur_berbagi() {
        // Pemilik: halaman berikutnya melanjutkan dari penerima terakhir.
        let mut fake = guru(Some(package(GURU, Vec::new())));
        fake.eligible = vec![FRIEND, OTHER];
        let uc = ManagePackages::new(&fake, &fake);
        let input = ListRecipientsInput {
            cursor: None,
            limit: Some(1),
        };
        let page = uc
            .recipients(&principal(GURU), PACKAGE, input)
            .await
            .unwrap();
        assert_eq!(page.items.len(), 1);
        assert_eq!(page.items[0].user_id, FRIEND);
        let next = ListRecipientsInput {
            cursor: page.next_cursor,
            limit: None,
        };
        uc.recipients(&principal(GURU), PACKAGE, next)
            .await
            .unwrap();
        {
            let queries = fake.recipient_queries.lock().unwrap();
            assert_eq!((queries[0].owner, queries[0].fetch), (GURU, 2));
            assert_eq!(queries[0].after, None);
            assert_eq!(
                queries[1].after,
                Some(StaffKey {
                    name: Some("Bu Teman".to_owned()),
                    username: "teman".to_owned(),
                })
            );
        }
        let input = ListRecipientsInput {
            cursor: Some("bukan cursor".to_owned()),
            limit: Some(0),
        };
        let err = uc
            .recipients(&principal(GURU), PACKAGE, input)
            .await
            .unwrap_err();
        assert_eq!(
            fields(&err),
            pairs(&[("cursor", "invalid"), ("limit", "invalid")])
        );

        // Penerima berbagi melihat paketnya, tetapi izin `questions:update` tetap dinilai.
        let mut fake = guru(Some(package(OTHER, vec![share(GURU, ShareMode::Copy)])));
        fake.allow = vec!["questions:view"];
        let uc = ManagePackages::new(&fake, &fake);
        let err = uc
            .recipients(&principal(GURU), PACKAGE, ListRecipientsInput::default())
            .await
            .unwrap_err();
        assert_eq!(err.code(), ErrorCode::Forbidden);
        assert_eq!(
            fake.authorized.lock().unwrap().as_slice(),
            [("questions:update", Some(OTHER))]
        );
        assert!(fake.recipient_queries.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn salin_butuh_mode_copy_bagi_guru_bukan_pemilik() {
        let fake = guru(Some(package(OTHER, vec![share(GURU, ShareMode::View)])));
        let uc = ManagePackages::new(&fake, &fake);
        let err = uc.copy(&principal(GURU), PACKAGE).await.unwrap_err();
        assert_eq!(err.code(), ErrorCode::Forbidden);
        assert!(fake.created.lock().unwrap().is_empty());

        let fake = guru(Some(package(OTHER, vec![share(GURU, ShareMode::Copy)])));
        let uc = ManagePackages::new(&fake, &fake);
        let copy = uc.copy(&principal(GURU), PACKAGE).await.unwrap();
        assert_eq!(copy.owner_id, GURU);
        assert_ne!(copy.id, PACKAGE);
        let (new, audit) = fake.created.lock().unwrap()[0].clone();
        assert_eq!(new.name.as_str(), "PSAT Bahasa Inggris");
        assert_eq!(new.subject_id.as_uuid(), SUBJECT);
        assert_eq!(audit.action, AuditAction::QuestionPackageCopy);
        assert_eq!(
            audit.details.get("source_id"),
            Some(&json!(PACKAGE.to_string()))
        );
    }
}
