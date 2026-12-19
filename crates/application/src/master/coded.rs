//! Mata pelajaran dan jenis ujian (PRD MST-09, 9; Q-112): kode unik per tenant yang dikapitalkan
//! sebelum disimpan dan diperiksa keunikannya, serta nama wajib. Satu use case untuk kedua entitas
//! ([`MasterEntity`]). Lihat dengan `master:view`, ubah dengan `master:manage`.

use std::marker::PhantomData;

use domain::authz::catalog::perm;
use domain::master::{MasterCode, MasterEntity, MasterName};
use shared::error::AppError;
use uuid::Uuid;

use super::{Fields, field};
use crate::ports::authz::{Action, Authorizer, Principal, Resource};
use crate::ports::master::{
    CodedPatch, CodedRecord, CodedStore, CreateCodedOutcome, DeleteCodedOutcome, NewCodedRecord,
    UpdateCodedOutcome,
};

/// Body `POST`; field yang tidak dikirim berupa string kosong.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CreateCodedInput {
    pub code: String,
    pub name: String,
}

/// Body `PATCH`; `None` = tidak diubah.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UpdateCodedInput {
    pub code: Option<String>,
    pub name: Option<String>,
}

impl Fields {
    fn master_code(&mut self, text: &str) -> Option<MasterCode> {
        if text.trim().is_empty() {
            self.push("code", "required");
            return None;
        }
        let code = MasterCode::parse(text).ok();
        if code.is_none() {
            self.push("code", "invalid");
        }
        code
    }

    fn master_name(&mut self, text: &str) -> Option<MasterName> {
        if text.trim().is_empty() {
            self.push("name", "required");
            return None;
        }
        let name = MasterName::parse(text).ok();
        if name.is_none() {
            self.push("name", "invalid");
        }
        name
    }
}

/// Kelola mata pelajaran ([`domain::master::Subject`]) atau jenis ujian
/// ([`domain::master::ExamType`]).
pub struct ManageCoded<E, S, A> {
    store: S,
    authorizer: A,
    entity: PhantomData<fn() -> E>,
}

impl<E, S: Clone, A: Clone> Clone for ManageCoded<E, S, A> {
    fn clone(&self) -> Self {
        Self {
            store: self.store.clone(),
            authorizer: self.authorizer.clone(),
            entity: PhantomData,
        }
    }
}

impl<E, S, A> ManageCoded<E, S, A>
where
    E: MasterEntity,
    S: CodedStore<E>,
    A: Authorizer,
{
    pub fn new(store: S, authorizer: A) -> Self {
        Self {
            store,
            authorizer,
            entity: PhantomData,
        }
    }

    async fn permit(&self, who: &Principal, action: Action) -> Result<(), AppError> {
        self.authorizer
            .authorize(who, action, &Resource::tenant(who.tenant))
            .await
    }

    /// Yang belum dihapus, urut kode.
    pub async fn list(&self, who: &Principal) -> Result<Vec<CodedRecord<E>>, AppError> {
        self.permit(who, perm::MASTER_VIEW).await?;
        Ok(self.store.list(who.tenant).await?)
    }

    pub async fn create(
        &self,
        who: &Principal,
        input: CreateCodedInput,
    ) -> Result<CodedRecord<E>, AppError> {
        self.permit(who, perm::MASTER_MANAGE).await?;
        let mut fields = Fields::default();
        let code = fields.master_code(&input.code);
        let name = fields.master_name(&input.name);
        fields.finish()?;
        let (Some(code), Some(name)) = (code, name) else {
            return Err(AppError::internal("masukan data master tidak lengkap"));
        };
        let record = NewCodedRecord {
            id: E::id_from_uuid(Uuid::now_v7()),
            code,
            name,
        };
        match self.store.create(who.tenant, &record).await? {
            CreateCodedOutcome::Created(record) => Ok(record),
            CreateCodedOutcome::CodeTaken => Err(field("code", "taken")),
        }
    }

    /// Mengubah kode atau nama; kode paket soal yang sudah terbentuk tidak ikut berubah (Q-112).
    pub async fn update(
        &self,
        who: &Principal,
        id: E::Id,
        input: UpdateCodedInput,
    ) -> Result<CodedRecord<E>, AppError> {
        self.permit(who, perm::MASTER_MANAGE).await?;
        let mut fields = Fields::default();
        let code = input.code.as_deref().map(|text| fields.master_code(text));
        let name = input.name.as_deref().map(|text| fields.master_name(text));
        fields.finish()?;
        let patch = CodedPatch {
            code: code.flatten(),
            name: name.flatten(),
        };
        match self.store.update(who.tenant, id, &patch).await? {
            UpdateCodedOutcome::Updated(record) => Ok(record),
            UpdateCodedOutcome::NotFound => Err(AppError::not_found(E::ENTITY)),
            UpdateCodedOutcome::CodeTaken => Err(field("code", "taken")),
        }
    }

    /// Soft delete (BE §10.5); yang masih dipakai paket soal ditolak `in_use` (Q-125).
    pub async fn delete(&self, who: &Principal, id: E::Id) -> Result<(), AppError> {
        self.permit(who, perm::MASTER_MANAGE).await?;
        match self.store.delete(who.tenant, id).await? {
            DeleteCodedOutcome::Deleted => Ok(()),
            DeleteCodedOutcome::NotFound => Err(AppError::not_found(E::ENTITY)),
            DeleteCodedOutcome::InUse => Err(field("id", "in_use")),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::net::{IpAddr, Ipv4Addr};
    use std::sync::Mutex;

    use domain::identity::{SessionId, UserId};
    use domain::master::{ExamType, Subject, SubjectId};
    use domain::tenant::TenantId;
    use serde_json::json;
    use shared::error::{DenyReason, ErrorCode};
    use time::OffsetDateTime;

    use super::*;
    use crate::ports::authz::EffectivePermissions;
    use crate::ports::master::MasterPortError;

    const TENANT: TenantId = TenantId::from_uuid(Uuid::from_u128(1));
    const SUBJECT: SubjectId = SubjectId::from_uuid(Uuid::from_u128(11));

    fn principal() -> Principal {
        Principal {
            tenant: TENANT,
            user: UserId::from_uuid(Uuid::from_u128(2)),
            session: SessionId::from_uuid(Uuid::from_u128(3)),
            impersonating: false,
            client_ip: IpAddr::V4(Ipv4Addr::LOCALHOST),
        }
    }

    fn record<E: MasterEntity>(id: E::Id, code: &str, name: &str) -> CodedRecord<E> {
        CodedRecord {
            id,
            code: code.to_owned(),
            name: name.to_owned(),
            created_at: OffsetDateTime::UNIX_EPOCH,
            updated_at: OffsetDateTime::UNIX_EPOCH,
        }
    }

    #[derive(Default)]
    struct Fake {
        allow: Vec<&'static str>,
        authorized: Mutex<Vec<&'static str>>,
        created: Mutex<Vec<(Uuid, String, String)>>,
        patches: Mutex<Vec<CodedPatch>>,
        code_taken: bool,
        missing: bool,
        in_use: bool,
    }

    impl Authorizer for &Fake {
        async fn authorize(
            &self,
            _: &Principal,
            action: Action,
            _: &Resource,
        ) -> Result<(), AppError> {
            self.authorized.lock().unwrap().push(action.key);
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
            Err(AppError::internal("tidak dipakai"))
        }
    }

    impl<E: MasterEntity> CodedStore<E> for &Fake {
        async fn list(&self, _: TenantId) -> Result<Vec<CodedRecord<E>>, MasterPortError> {
            Ok(vec![record(
                E::id_from_uuid(Uuid::from_u128(11)),
                "BING",
                "Bahasa Inggris",
            )])
        }

        async fn create(
            &self,
            _: TenantId,
            new: &NewCodedRecord<E>,
        ) -> Result<CreateCodedOutcome<E>, MasterPortError> {
            self.created.lock().unwrap().push((
                E::id_as_uuid(new.id),
                new.code.as_str().to_owned(),
                new.name.as_str().to_owned(),
            ));
            Ok(if self.code_taken {
                CreateCodedOutcome::CodeTaken
            } else {
                CreateCodedOutcome::Created(record(new.id, new.code.as_str(), new.name.as_str()))
            })
        }

        async fn update(
            &self,
            _: TenantId,
            id: E::Id,
            patch: &CodedPatch,
        ) -> Result<UpdateCodedOutcome<E>, MasterPortError> {
            self.patches.lock().unwrap().push(patch.clone());
            Ok(if self.missing {
                UpdateCodedOutcome::NotFound
            } else if self.code_taken {
                UpdateCodedOutcome::CodeTaken
            } else {
                UpdateCodedOutcome::Updated(record(id, "BING", "Bahasa Inggris"))
            })
        }

        async fn delete(
            &self,
            _: TenantId,
            _: E::Id,
        ) -> Result<DeleteCodedOutcome, MasterPortError> {
            Ok(if self.missing {
                DeleteCodedOutcome::NotFound
            } else if self.in_use {
                DeleteCodedOutcome::InUse
            } else {
                DeleteCodedOutcome::Deleted
            })
        }
    }

    fn manager() -> Fake {
        Fake {
            allow: vec!["master:view", "master:manage"],
            ..Fake::default()
        }
    }

    fn subjects(fake: &Fake) -> ManageCoded<Subject, &Fake, &Fake> {
        ManageCoded::new(fake, fake)
    }

    fn fields(err: &AppError) -> Vec<(String, String)> {
        assert_eq!(err.code(), ErrorCode::ValidationFailed, "{err:?}");
        match err {
            AppError::Validation { fields, .. } => fields
                .iter()
                .map(|f| (f.field.clone(), f.code.clone()))
                .collect(),
            _ => Vec::new(),
        }
    }

    fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
        list.iter()
            .map(|(f, c)| ((*f).to_owned(), (*c).to_owned()))
            .collect()
    }

    fn input(code: &str, name: &str) -> CreateCodedInput {
        CreateCodedInput {
            code: code.to_owned(),
            name: name.to_owned(),
        }
    }

    #[tokio::test]
    async fn izin_dicek_sebelum_masukan() {
        let fake = Fake {
            allow: vec!["master:view"],
            ..Fake::default()
        };
        let subjects = subjects(&fake);
        assert_eq!(subjects.list(&principal()).await.expect("lihat").len(), 1);
        let err = subjects
            .create(&principal(), input("BING", "Bahasa Inggris"))
            .await
            .expect_err("tanpa master:manage");
        assert_eq!(err.code(), ErrorCode::Forbidden);
        let err = subjects
            .update(&principal(), SUBJECT, UpdateCodedInput::default())
            .await
            .expect_err("tanpa master:manage");
        assert_eq!(err.code(), ErrorCode::Forbidden);
        let err = subjects
            .delete(&principal(), SUBJECT)
            .await
            .expect_err("tanpa master:manage");
        assert_eq!(err.code(), ErrorCode::Forbidden);
        assert_eq!(
            *fake.authorized.lock().unwrap(),
            [
                "master:view",
                "master:manage",
                "master:manage",
                "master:manage"
            ]
        );
        assert!(fake.created.lock().unwrap().is_empty());
        assert!(fake.patches.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn buat_mengkapitalkan_kode_dan_memvalidasi_semua_field() {
        let fake = manager();
        let subjects = subjects(&fake);
        let long = "n".repeat(101);
        for (body, expected) in [
            (
                CreateCodedInput::default(),
                pairs(&[("code", "required"), ("name", "required")]),
            ),
            (
                input("B-ING", &long),
                pairs(&[("code", "invalid"), ("name", "invalid")]),
            ),
            (
                input("ABCDEFGHIJK", "  "),
                pairs(&[("code", "invalid"), ("name", "required")]),
            ),
        ] {
            let err = subjects
                .create(&principal(), body)
                .await
                .expect_err("tidak sah");
            assert_eq!(fields(&err), expected);
        }
        assert!(fake.created.lock().unwrap().is_empty());

        let created = subjects
            .create(&principal(), input(" bing ", "  Bahasa Inggris "))
            .await
            .expect("dibuat");
        assert_eq!(
            (created.code.as_str(), created.name.as_str()),
            ("BING", "Bahasa Inggris")
        );
        let stored = fake.created.lock().unwrap().clone();
        assert_eq!(stored.len(), 1);
        assert_eq!(stored[0].0, created.id.as_uuid());
        assert_eq!(stored[0].0.get_version_num(), 7, "UUIDv7 (BE §10.2)");
    }

    #[tokio::test]
    async fn kode_dipakai_menjadi_taken() {
        let fake = Fake {
            code_taken: true,
            ..manager()
        };
        let exam_types: ManageCoded<ExamType, _, _> = ManageCoded::new(&fake, &fake);
        let err = exam_types
            .create(&principal(), input("PSAT", "Penilaian Sumatif Akhir Tahun"))
            .await
            .expect_err("kode dipakai");
        assert_eq!(fields(&err), pairs(&[("code", "taken")]));
        let err = exam_types
            .update(
                &principal(),
                ExamType::id_from_uuid(Uuid::from_u128(12)),
                UpdateCodedInput {
                    code: Some("pts".to_owned()),
                    ..UpdateCodedInput::default()
                },
            )
            .await
            .expect_err("kode dipakai");
        assert_eq!(fields(&err), pairs(&[("code", "taken")]));
    }

    #[tokio::test]
    async fn ubah_hanya_field_yang_dikirim() {
        let fake = manager();
        let subjects = subjects(&fake);
        let err = subjects
            .update(
                &principal(),
                SUBJECT,
                UpdateCodedInput {
                    code: Some(" ".to_owned()),
                    name: Some(String::new()),
                },
            )
            .await
            .expect_err("tidak sah");
        assert_eq!(
            fields(&err),
            pairs(&[("code", "required"), ("name", "required")])
        );
        assert!(fake.patches.lock().unwrap().is_empty());

        for (body, patch) in [
            (UpdateCodedInput::default(), CodedPatch::default()),
            (
                UpdateCodedInput {
                    code: Some(" mtk ".to_owned()),
                    ..UpdateCodedInput::default()
                },
                CodedPatch {
                    code: MasterCode::parse("MTK").ok(),
                    name: None,
                },
            ),
            (
                UpdateCodedInput {
                    name: Some(" Matematika ".to_owned()),
                    ..UpdateCodedInput::default()
                },
                CodedPatch {
                    code: None,
                    name: MasterName::parse("Matematika").ok(),
                },
            ),
        ] {
            fake.patches.lock().unwrap().clear();
            subjects
                .update(&principal(), SUBJECT, body)
                .await
                .expect("diubah");
            assert_eq!(*fake.patches.lock().unwrap(), [patch]);
        }
    }

    #[tokio::test]
    async fn tidak_ditemukan_memakai_nama_entitas() {
        let missing = Fake {
            missing: true,
            ..manager()
        };
        let err = subjects(&missing)
            .update(&principal(), SUBJECT, UpdateCodedInput::default())
            .await
            .expect_err("tidak ada");
        assert_eq!(err.code(), ErrorCode::NotFound);
        assert!(
            matches!(err, AppError::NotFound { entity: "subject" }),
            "{err:?}"
        );
        let exam_types: ManageCoded<ExamType, _, _> = ManageCoded::new(&missing, &missing);
        let err = exam_types
            .delete(&principal(), ExamType::id_from_uuid(Uuid::from_u128(12)))
            .await
            .expect_err("tidak ada");
        assert_eq!(err.code(), ErrorCode::NotFound);
        assert!(
            matches!(
                err,
                AppError::NotFound {
                    entity: "exam_type"
                }
            ),
            "{err:?}"
        );

        let fake = manager();
        subjects(&fake)
            .delete(&principal(), SUBJECT)
            .await
            .expect("dihapus");
    }

    #[tokio::test]
    async fn yang_dipakai_paket_soal_menjadi_in_use() {
        let fake = Fake {
            in_use: true,
            ..manager()
        };
        let err = subjects(&fake)
            .delete(&principal(), SUBJECT)
            .await
            .expect_err("dipakai");
        assert_eq!(fields(&err), pairs(&[("id", "in_use")]));
    }
}
