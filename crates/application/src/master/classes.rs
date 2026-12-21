//! Kelas (PRD MST-04, 8, 9; Q-111): kode unik per tenant yang dinormalisasi sebelum disimpan dan
//! diperiksa keunikannya, jurusan opsional, dan tingkat yang harus termasuk tingkat tenant
//! (PRD 4.6). Lihat dengan `master:view`, ubah dengan `master:manage`.

use domain::authz::catalog::perm;
use domain::master::{ClassCode, ClassId, ClassMajor};
use shared::error::AppError;
use uuid::Uuid;

use super::{Fields, field};
use crate::ports::authz::{Action, Authorizer, Principal, Resource};
use crate::ports::master::{
    Class, ClassPatch, ClassStore, CreateClassOutcome, DeleteClassOutcome, NewClass,
    UpdateClassOutcome,
};

/// Body `POST /admin/classes`; `class_code` yang tidak dikirim berupa string kosong.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CreateClassInput {
    pub class_code: String,
    /// `None` atau kosong = tanpa jurusan.
    pub major: Option<String>,
    /// `None` = tidak dikirim.
    pub grade_level: Option<i64>,
}

/// Body `PATCH /admin/classes/{id}`; `None` = tidak diubah.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UpdateClassInput {
    pub class_code: Option<String>,
    /// String kosong mengosongkan jurusan.
    pub major: Option<String>,
    pub grade_level: Option<i64>,
}

impl Fields {
    fn class_code(&mut self, text: &str) -> Option<ClassCode> {
        if text.trim().is_empty() {
            self.push("class_code", "required");
            return None;
        }
        let code = ClassCode::parse(text).ok();
        if code.is_none() {
            self.push("class_code", "invalid");
        }
        code
    }

    /// Luar `None` = tidak sah; dalam `None` = tanpa jurusan.
    fn major(&mut self, text: &str) -> Option<Option<ClassMajor>> {
        let major = ClassMajor::parse(text).ok();
        if major.is_none() {
            self.push("major", "invalid");
        }
        major
    }

    /// Tingkat yang termasuk `allowed`.
    fn grade_level(&mut self, value: i64, allowed: &[u8]) -> Option<u8> {
        let level = u8::try_from(value)
            .ok()
            .filter(|level| allowed.contains(level));
        if level.is_none() {
            self.push("grade_level", "invalid");
        }
        level
    }
}

/// Kelola kelas tenant.
#[derive(Clone)]
pub struct ManageClasses<S, A> {
    store: S,
    authorizer: A,
}

impl<S, A> ManageClasses<S, A>
where
    S: ClassStore,
    A: Authorizer,
{
    pub fn new(store: S, authorizer: A) -> Self {
        Self { store, authorizer }
    }

    async fn permit(&self, who: &Principal, action: Action) -> Result<(), AppError> {
        self.authorizer
            .authorize(who, action, &Resource::tenant(who.tenant))
            .await
    }

    /// Tingkat dari body, diperiksa terhadap tingkat tenant hanya bila dikirim.
    async fn grade_level(
        &self,
        who: &Principal,
        fields: &mut Fields,
        value: i64,
    ) -> Result<Option<u8>, AppError> {
        let allowed = self.store.grade_levels(who.tenant).await?;
        Ok(fields.grade_level(value, &allowed))
    }

    /// Kelas yang belum dihapus, urut tingkat lalu kode.
    pub async fn list(&self, who: &Principal) -> Result<Vec<Class>, AppError> {
        self.permit(who, perm::MASTER_VIEW).await?;
        Ok(self.store.list(who.tenant).await?)
    }

    /// Kelas baru dengan kode yang sudah dinormalisasi.
    pub async fn create(
        &self,
        who: &Principal,
        input: CreateClassInput,
    ) -> Result<Class, AppError> {
        self.permit(who, perm::MASTER_MANAGE).await?;
        let mut fields = Fields::default();
        let code = fields.class_code(&input.class_code);
        let major = input
            .major
            .as_deref()
            .and_then(|text| fields.major(text))
            .flatten();
        let grade_level = match input.grade_level {
            Some(value) => self.grade_level(who, &mut fields, value).await?,
            None => {
                fields.push("grade_level", "required");
                None
            }
        };
        fields.finish()?;
        let (Some(code), Some(grade_level)) = (code, grade_level) else {
            return Err(AppError::internal("masukan kelas tidak lengkap"));
        };
        let class = NewClass {
            id: ClassId::from_uuid(Uuid::now_v7()),
            code,
            major,
            grade_level,
        };
        match self.store.create(who.tenant, &class).await? {
            CreateClassOutcome::Created(class) => Ok(class),
            CreateClassOutcome::CodeTaken => Err(field("class_code", "taken")),
        }
    }

    /// Mengubah kode, jurusan, atau tingkat kelas.
    pub async fn update(
        &self,
        who: &Principal,
        id: ClassId,
        input: UpdateClassInput,
    ) -> Result<Class, AppError> {
        self.permit(who, perm::MASTER_MANAGE).await?;
        let mut fields = Fields::default();
        let code = input
            .class_code
            .as_deref()
            .map(|text| fields.class_code(text));
        let major = input.major.as_deref().map(|text| fields.major(text));
        let grade_level = match input.grade_level {
            Some(value) => self.grade_level(who, &mut fields, value).await?,
            None => None,
        };
        fields.finish()?;
        let patch = ClassPatch {
            code: code.flatten(),
            major: major.flatten(),
            grade_level,
        };
        match self.store.update(who.tenant, id, &patch).await? {
            UpdateClassOutcome::Updated(class) => Ok(class),
            UpdateClassOutcome::NotFound => Err(AppError::not_found("class")),
            UpdateClassOutcome::CodeTaken => Err(field("class_code", "taken")),
        }
    }

    /// Soft delete (BE §10.5); yang masih menjadi kelas peserta ujian ditolak `in_use` (Q-129).
    pub async fn delete(&self, who: &Principal, id: ClassId) -> Result<(), AppError> {
        self.permit(who, perm::MASTER_MANAGE).await?;
        match self.store.delete(who.tenant, id).await? {
            DeleteClassOutcome::Deleted => Ok(()),
            DeleteClassOutcome::NotFound => Err(AppError::not_found("class")),
            DeleteClassOutcome::InUse => Err(field("id", "in_use")),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::net::{IpAddr, Ipv4Addr};
    use std::sync::Mutex;

    use domain::identity::{SessionId, UserId};
    use domain::tenant::TenantId;
    use serde_json::json;
    use shared::error::{DenyReason, ErrorCode};
    use time::OffsetDateTime;

    use super::*;
    use crate::ports::authz::EffectivePermissions;
    use crate::ports::master::MasterPortError;

    const TENANT: TenantId = TenantId::from_uuid(Uuid::from_u128(1));
    const CLASS: ClassId = ClassId::from_uuid(Uuid::from_u128(9));

    fn principal() -> Principal {
        Principal {
            tenant: TENANT,
            user: UserId::from_uuid(Uuid::from_u128(2)),
            session: SessionId::from_uuid(Uuid::from_u128(3)),
            impersonating: false,
            client_ip: IpAddr::V4(Ipv4Addr::LOCALHOST),
        }
    }

    fn class(code: &str, major: Option<&str>, grade_level: u8) -> Class {
        Class {
            id: CLASS,
            class_code: code.to_owned(),
            major: major.map(str::to_owned),
            grade_level,
            created_at: OffsetDateTime::UNIX_EPOCH,
            updated_at: OffsetDateTime::UNIX_EPOCH,
        }
    }

    /// Tenant SMA: tingkat sah 10–12.
    #[derive(Default)]
    struct Fake {
        allow: Vec<&'static str>,
        authorized: Mutex<Vec<&'static str>>,
        grade_reads: Mutex<usize>,
        created: Mutex<Vec<NewClass>>,
        patches: Mutex<Vec<ClassPatch>>,
        code_taken: bool,
        missing: bool,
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

    impl ClassStore for &Fake {
        async fn grade_levels(&self, _: TenantId) -> Result<Vec<u8>, MasterPortError> {
            *self.grade_reads.lock().unwrap() += 1;
            Ok(vec![10, 11, 12])
        }

        async fn list(&self, _: TenantId) -> Result<Vec<Class>, MasterPortError> {
            Ok(vec![class("X-IPA-1", Some("IPA"), 10)])
        }

        async fn create(
            &self,
            _: TenantId,
            new: &NewClass,
        ) -> Result<CreateClassOutcome, MasterPortError> {
            self.created.lock().unwrap().push(new.clone());
            if self.code_taken {
                return Ok(CreateClassOutcome::CodeTaken);
            }
            let mut created = class(
                new.code.as_str(),
                new.major.as_ref().map(ClassMajor::as_str),
                new.grade_level,
            );
            created.id = new.id;
            Ok(CreateClassOutcome::Created(created))
        }

        async fn update(
            &self,
            _: TenantId,
            _: ClassId,
            patch: &ClassPatch,
        ) -> Result<UpdateClassOutcome, MasterPortError> {
            self.patches.lock().unwrap().push(patch.clone());
            Ok(if self.missing {
                UpdateClassOutcome::NotFound
            } else if self.code_taken {
                UpdateClassOutcome::CodeTaken
            } else {
                UpdateClassOutcome::Updated(class("X-IPA-1", None, 10))
            })
        }

        async fn delete(
            &self,
            _: TenantId,
            _: ClassId,
        ) -> Result<DeleteClassOutcome, MasterPortError> {
            Ok(if self.missing {
                DeleteClassOutcome::NotFound
            } else {
                DeleteClassOutcome::Deleted
            })
        }
    }

    fn manager() -> Fake {
        Fake {
            allow: vec!["master:view", "master:manage"],
            ..Fake::default()
        }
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

    fn input(code: &str, major: Option<&str>, grade_level: Option<i64>) -> CreateClassInput {
        CreateClassInput {
            class_code: code.to_owned(),
            major: major.map(str::to_owned),
            grade_level,
        }
    }

    #[tokio::test]
    async fn izin_dicek_sebelum_masukan() {
        let fake = Fake {
            allow: vec!["master:view"],
            ..Fake::default()
        };
        let classes = ManageClasses::new(&fake, &fake);
        assert_eq!(classes.list(&principal()).await.expect("lihat").len(), 1);
        let err = classes
            .create(&principal(), input("X-1", None, Some(10)))
            .await
            .expect_err("tanpa master:manage");
        assert_eq!(err.code(), ErrorCode::Forbidden);
        let err = classes
            .update(
                &principal(),
                CLASS,
                UpdateClassInput {
                    grade_level: Some(11),
                    ..UpdateClassInput::default()
                },
            )
            .await
            .expect_err("tanpa master:manage");
        assert_eq!(err.code(), ErrorCode::Forbidden);
        let err = classes
            .delete(&principal(), CLASS)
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
        assert_eq!(*fake.grade_reads.lock().unwrap(), 0);
        assert!(fake.created.lock().unwrap().is_empty());
        assert!(fake.patches.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn buat_menormalisasi_dan_memvalidasi_semua_field() {
        let fake = manager();
        let classes = ManageClasses::new(&fake, &fake);
        let long = "J".repeat(65);
        for (body, expected) in [
            (
                CreateClassInput::default(),
                pairs(&[("class_code", "required"), ("grade_level", "required")]),
            ),
            (
                input("  ", Some(""), None),
                pairs(&[("class_code", "required"), ("grade_level", "required")]),
            ),
            (
                input("X--1", Some(&long), Some(9)),
                pairs(&[
                    ("class_code", "invalid"),
                    ("major", "invalid"),
                    ("grade_level", "invalid"),
                ]),
            ),
            (
                input("X-1", None, Some(-10)),
                pairs(&[("grade_level", "invalid")]),
            ),
            (
                input("X-1", None, Some(266)),
                pairs(&[("grade_level", "invalid")]),
            ),
        ] {
            let err = classes
                .create(&principal(), body)
                .await
                .expect_err("tidak sah");
            assert_eq!(fields(&err), expected);
        }
        assert!(fake.created.lock().unwrap().is_empty());

        let created = classes
            .create(&principal(), input(" x ipa_1 ", Some("  IPA "), Some(10)))
            .await
            .expect("dibuat");
        assert_eq!(created.class_code, "X-IPA-1");
        assert_eq!(created.major.as_deref(), Some("IPA"));
        assert_eq!(created.grade_level, 10);
        {
            let stored = fake.created.lock().unwrap();
            assert_eq!(stored.len(), 1);
            assert_eq!(stored[0].id, created.id);
            assert_eq!(
                stored[0].id.as_uuid().get_version_num(),
                7,
                "UUIDv7 (BE §10.2)"
            );
        }

        let fake = manager();
        ManageClasses::new(&fake, &fake)
            .create(&principal(), input("XII", Some("   "), Some(12)))
            .await
            .expect("tanpa jurusan");
        assert_eq!(fake.created.lock().unwrap()[0].major, None);
    }

    #[tokio::test]
    async fn kode_dipakai_menjadi_taken() {
        let fake = Fake {
            code_taken: true,
            ..manager()
        };
        let classes = ManageClasses::new(&fake, &fake);
        let err = classes
            .create(&principal(), input("X-1", None, Some(10)))
            .await
            .expect_err("kode dipakai");
        assert_eq!(fields(&err), pairs(&[("class_code", "taken")]));
        let err = classes
            .update(
                &principal(),
                CLASS,
                UpdateClassInput {
                    class_code: Some("x 2".to_owned()),
                    ..UpdateClassInput::default()
                },
            )
            .await
            .expect_err("kode dipakai");
        assert_eq!(fields(&err), pairs(&[("class_code", "taken")]));
    }

    #[tokio::test]
    async fn ubah_hanya_field_yang_dikirim() {
        let fake = manager();
        let classes = ManageClasses::new(&fake, &fake);
        let err = classes
            .update(
                &principal(),
                CLASS,
                UpdateClassInput {
                    class_code: Some(String::new()),
                    major: Some("x".repeat(65)),
                    grade_level: Some(7),
                },
            )
            .await
            .expect_err("tidak sah");
        assert_eq!(
            fields(&err),
            pairs(&[
                ("class_code", "required"),
                ("major", "invalid"),
                ("grade_level", "invalid")
            ])
        );
        assert!(fake.patches.lock().unwrap().is_empty());

        for (body, patch) in [
            (UpdateClassInput::default(), ClassPatch::default()),
            (
                UpdateClassInput {
                    class_code: Some("xi ips 2".to_owned()),
                    major: Some(String::new()),
                    ..UpdateClassInput::default()
                },
                ClassPatch {
                    code: ClassCode::parse("XI-IPS-2").ok(),
                    major: Some(None),
                    grade_level: None,
                },
            ),
            (
                UpdateClassInput {
                    major: Some(" IPS ".to_owned()),
                    grade_level: Some(11),
                    ..UpdateClassInput::default()
                },
                ClassPatch {
                    code: None,
                    major: Some(ClassMajor::parse("IPS").ok().flatten()),
                    grade_level: Some(11),
                },
            ),
        ] {
            fake.patches.lock().unwrap().clear();
            classes
                .update(&principal(), CLASS, body)
                .await
                .expect("diubah");
            assert_eq!(*fake.patches.lock().unwrap(), [patch]);
        }
        assert_eq!(
            *fake.grade_reads.lock().unwrap(),
            2,
            "tingkat tenant dibaca hanya bila grade_level dikirim"
        );
    }

    #[tokio::test]
    async fn tidak_ditemukan() {
        let missing = Fake {
            missing: true,
            ..manager()
        };
        let classes = ManageClasses::new(&missing, &missing);
        let err = classes
            .update(&principal(), CLASS, UpdateClassInput::default())
            .await
            .expect_err("tidak ada");
        assert_eq!(err.code(), ErrorCode::NotFound);
        let err = classes
            .delete(&principal(), CLASS)
            .await
            .expect_err("tidak ada");
        assert_eq!(err.code(), ErrorCode::NotFound);

        let fake = manager();
        ManageClasses::new(&fake, &fake)
            .delete(&principal(), CLASS)
            .await
            .expect("dihapus");
    }
}
