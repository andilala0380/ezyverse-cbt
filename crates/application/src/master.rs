//! Data master tenant (PRD 6.3, 9: `/admin/*`, `master:*`). F1-01.1: tahun ajaran (MST-07, Q-110).
//! F1-01.2: kelas ([`classes`], MST-04, Q-111). F1-01.3: mata pelajaran dan jenis ujian
//! ([`coded`], MST-09, Q-112). F1-01.4: sesi dan ruang ujian ([`slots`], MST-06, Q-113).
//! F1-02.1: siswa ([`students`], MST-01, AUTH-10, Q-114).
//!
//! Izin dicek lewat [`Authorizer`] atas sumber daya tenant (ABAC-04 ikut berlaku) sebelum masukan
//! diperiksa. Galat masukan dikumpulkan per field sebagai `validation_failed` (`required`,
//! `invalid`, `taken`).

use std::collections::BTreeSet;

use domain::authz::catalog::perm;
use domain::master::{AcademicYearId, AcademicYearName, AcademicYearPeriod, parse_date};
use shared::error::{AppError, FieldError};
use shared::pagination::MAX_LIMIT;
use time::Date;
use uuid::Uuid;

use crate::ports::authz::{Authorizer, Principal, Resource};
use crate::ports::master::{
    AcademicYear, AcademicYearPatch, AcademicYearStore, CreateYearOutcome, DeleteYearOutcome,
    MasterPortError, NewAcademicYear, UpdateYearOutcome,
};

pub mod classes;
pub mod coded;
pub mod slots;
pub mod students;

impl From<MasterPortError> for AppError {
    fn from(err: MasterPortError) -> Self {
        AppError::internal(err)
    }
}

/// Body `POST /admin/academic-years`; field yang tidak dikirim berupa string kosong.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CreateYearInput {
    pub name: String,
    /// `YYYY-MM-DD`.
    pub start_date: String,
    /// `YYYY-MM-DD`.
    pub end_date: String,
}

/// Body `PATCH /admin/academic-years/{id}`; `None` = tidak diubah.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UpdateYearInput {
    pub name: Option<String>,
    pub start_date: Option<String>,
    pub end_date: Option<String>,
    /// Hanya `true` (aktifkan) yang sah; menonaktifkan berarti mengaktifkan tahun lain (Q-110).
    pub is_active: Option<bool>,
}

/// Galat per field, urut seperti field body.
#[derive(Default)]
pub(crate) struct Fields(Vec<FieldError>);

impl Fields {
    pub(crate) fn push(&mut self, field: &str, code: &str) {
        self.0.push(FieldError {
            field: field.to_owned(),
            code: code.to_owned(),
        });
    }

    fn name(&mut self, text: &str) -> Option<AcademicYearName> {
        if text.is_empty() {
            self.push("name", "required");
            return None;
        }
        let name = AcademicYearName::parse(text).ok();
        if name.is_none() {
            self.push("name", "invalid");
        }
        name
    }

    fn date(&mut self, field: &str, text: &str) -> Option<Date> {
        if text.is_empty() {
            self.push(field, "required");
            return None;
        }
        let date = parse_date(text);
        if date.is_none() {
            self.push(field, "invalid");
        }
        date
    }

    /// Rentang tanggal; yang terbalik dilaporkan pada `end_date`.
    fn period(&mut self, start: Date, end: Date) -> Option<AcademicYearPeriod> {
        let period = AcademicYearPeriod::new(start, end).ok();
        if period.is_none() {
            self.push("end_date", "invalid");
        }
        period
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(crate) fn into_inner(self) -> Vec<FieldError> {
        self.0
    }

    pub(crate) fn finish(self) -> Result<(), AppError> {
        if self.0.is_empty() {
            Ok(())
        } else {
            Err(AppError::validation(self.0))
        }
    }
}

pub(crate) fn field(name: &str, code: &str) -> AppError {
    let mut fields = Fields::default();
    fields.push(name, code);
    AppError::validation(fields.0)
}

/// ID yang dipilih untuk tindakan massal: 1–[`MAX_LIMIT`], tanpa ganda dan urut, sehingga pilihan
/// yang sama selalu sama.
pub(crate) fn selected_ids(name: &str, texts: &[String]) -> Result<BTreeSet<Uuid>, AppError> {
    let ids: Option<BTreeSet<_>> = texts
        .iter()
        .map(|text| Uuid::parse_str(text.trim()).ok())
        .collect();
    let most = usize::try_from(MAX_LIMIT).unwrap_or(usize::MAX);
    match ids {
        Some(ids) if ids.is_empty() => Err(field(name, "required")),
        Some(ids) if ids.len() <= most => Ok(ids),
        _ => Err(field(name, "invalid")),
    }
}

/// Kelola tahun ajaran: lihat dengan `master:view`, ubah dengan `master:manage`.
#[derive(Clone)]
pub struct ManageAcademicYears<S, A> {
    store: S,
    authorizer: A,
}

impl<S, A> ManageAcademicYears<S, A>
where
    S: AcademicYearStore,
    A: Authorizer,
{
    pub fn new(store: S, authorizer: A) -> Self {
        Self { store, authorizer }
    }

    async fn permit(
        &self,
        who: &Principal,
        action: crate::ports::authz::Action,
    ) -> Result<(), AppError> {
        self.authorizer
            .authorize(who, action, &Resource::tenant(who.tenant))
            .await
    }

    /// Tahun ajaran yang belum dihapus, terbaru dulu.
    pub async fn list(&self, who: &Principal) -> Result<Vec<AcademicYear>, AppError> {
        self.permit(who, perm::MASTER_VIEW).await?;
        Ok(self.store.list(who.tenant).await?)
    }

    /// Tahun ajaran baru; yang pertama otomatis aktif (Q-110).
    pub async fn create(
        &self,
        who: &Principal,
        input: CreateYearInput,
    ) -> Result<AcademicYear, AppError> {
        self.permit(who, perm::MASTER_MANAGE).await?;
        let mut fields = Fields::default();
        let name = fields.name(&input.name);
        let start = fields.date("start_date", &input.start_date);
        let end = fields.date("end_date", &input.end_date);
        let period = match (start, end) {
            (Some(start), Some(end)) => fields.period(start, end),
            _ => None,
        };
        fields.finish()?;
        let (Some(name), Some(period)) = (name, period) else {
            return Err(AppError::internal("masukan tahun ajaran tidak lengkap"));
        };
        let year = NewAcademicYear {
            id: AcademicYearId::from_uuid(Uuid::now_v7()),
            name,
            period,
        };
        match self.store.create(who.tenant, &year).await? {
            CreateYearOutcome::Created(year) => Ok(year),
            CreateYearOutcome::NameTaken => Err(field("name", "taken")),
        }
    }

    /// Mengubah nama, tanggal, atau mengaktifkan tahun ajaran.
    pub async fn update(
        &self,
        who: &Principal,
        id: AcademicYearId,
        input: UpdateYearInput,
    ) -> Result<AcademicYear, AppError> {
        self.permit(who, perm::MASTER_MANAGE).await?;
        let mut fields = Fields::default();
        let name = input.name.as_deref().map(|text| fields.name(text));
        let start = input
            .start_date
            .as_deref()
            .map(|text| fields.date("start_date", text));
        let end = input
            .end_date
            .as_deref()
            .map(|text| fields.date("end_date", text));
        if let (Some(Some(start)), Some(Some(end))) = (start, end) {
            fields.period(start, end);
        }
        if input.is_active == Some(false) {
            fields.push("is_active", "invalid");
        }
        fields.finish()?;
        let patch = AcademicYearPatch {
            name: name.flatten(),
            start_date: start.flatten(),
            end_date: end.flatten(),
            activate: input.is_active == Some(true),
        };
        match self.store.update(who.tenant, id, &patch).await? {
            UpdateYearOutcome::Updated(year) => Ok(year),
            UpdateYearOutcome::NotFound => Err(AppError::not_found("academic_year")),
            UpdateYearOutcome::NameTaken => Err(field("name", "taken")),
            UpdateYearOutcome::InvalidPeriod => Err(field("end_date", "invalid")),
        }
    }

    /// Soft delete; tahun aktif ditolak (Q-110).
    pub async fn delete(&self, who: &Principal, id: AcademicYearId) -> Result<(), AppError> {
        self.permit(who, perm::MASTER_MANAGE).await?;
        match self.store.delete(who.tenant, id).await? {
            DeleteYearOutcome::Deleted => Ok(()),
            DeleteYearOutcome::NotFound => Err(AppError::not_found("academic_year")),
            DeleteYearOutcome::Active => Err(field("is_active", "invalid")),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::net::{IpAddr, Ipv4Addr};
    use std::sync::Mutex;

    use domain::identity::{SessionId, UserId};
    use domain::master::format_date;
    use domain::tenant::TenantId;
    use serde_json::json;
    use shared::error::{DenyReason, ErrorCode};
    use time::OffsetDateTime;

    use super::*;
    use crate::ports::authz::{Action, EffectivePermissions};

    const TENANT: TenantId = TenantId::from_uuid(Uuid::from_u128(1));
    const YEAR: AcademicYearId = AcademicYearId::from_uuid(Uuid::from_u128(7));

    fn principal() -> Principal {
        Principal {
            tenant: TENANT,
            user: UserId::from_uuid(Uuid::from_u128(2)),
            session: SessionId::from_uuid(Uuid::from_u128(3)),
            impersonating: false,
            client_ip: IpAddr::V4(Ipv4Addr::LOCALHOST),
        }
    }

    fn year(name: &str, start: &str, end: &str) -> AcademicYear {
        AcademicYear {
            id: YEAR,
            name: name.to_owned(),
            start_date: parse_date(start).expect("tanggal"),
            end_date: parse_date(end).expect("tanggal"),
            is_active: true,
            created_at: OffsetDateTime::UNIX_EPOCH,
            updated_at: OffsetDateTime::UNIX_EPOCH,
        }
    }

    /// `allow`: izin yang diberikan; `outcome`: jawaban store berikutnya.
    #[derive(Default)]
    struct Fake {
        allow: Vec<&'static str>,
        authorized: Mutex<Vec<&'static str>>,
        created: Mutex<Vec<NewAcademicYear>>,
        patches: Mutex<Vec<AcademicYearPatch>>,
        name_taken: bool,
        missing: bool,
        active: bool,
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

    impl AcademicYearStore for &Fake {
        async fn list(&self, _: TenantId) -> Result<Vec<AcademicYear>, MasterPortError> {
            Ok(vec![year("2026/2027", "2026-07-13", "2027-06-30")])
        }

        async fn create(
            &self,
            _: TenantId,
            new: &NewAcademicYear,
        ) -> Result<CreateYearOutcome, MasterPortError> {
            self.created.lock().unwrap().push(new.clone());
            if self.name_taken {
                return Ok(CreateYearOutcome::NameTaken);
            }
            let mut created = year(
                new.name.as_str(),
                &format_date(new.period.start()),
                &format_date(new.period.end()),
            );
            created.id = new.id;
            Ok(CreateYearOutcome::Created(created))
        }

        async fn update(
            &self,
            _: TenantId,
            _: AcademicYearId,
            patch: &AcademicYearPatch,
        ) -> Result<UpdateYearOutcome, MasterPortError> {
            self.patches.lock().unwrap().push(patch.clone());
            Ok(if self.missing {
                UpdateYearOutcome::NotFound
            } else if self.name_taken {
                UpdateYearOutcome::NameTaken
            } else {
                UpdateYearOutcome::Updated(year("2026/2027", "2026-07-13", "2027-06-30"))
            })
        }

        async fn delete(
            &self,
            _: TenantId,
            _: AcademicYearId,
        ) -> Result<DeleteYearOutcome, MasterPortError> {
            Ok(if self.missing {
                DeleteYearOutcome::NotFound
            } else if self.active {
                DeleteYearOutcome::Active
            } else {
                DeleteYearOutcome::Deleted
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

    fn input(name: &str, start: &str, end: &str) -> CreateYearInput {
        CreateYearInput {
            name: name.to_owned(),
            start_date: start.to_owned(),
            end_date: end.to_owned(),
        }
    }

    #[tokio::test]
    async fn izin_dicek_sebelum_masukan() {
        let fake = Fake {
            allow: vec!["master:view"],
            ..Fake::default()
        };
        let years = ManageAcademicYears::new(&fake, &fake);
        assert_eq!(years.list(&principal()).await.expect("lihat").len(), 1);
        let err = years
            .create(&principal(), CreateYearInput::default())
            .await
            .expect_err("tanpa master:manage");
        assert_eq!(err.code(), ErrorCode::Forbidden);
        let err = years
            .update(&principal(), YEAR, UpdateYearInput::default())
            .await
            .expect_err("tanpa master:manage");
        assert_eq!(err.code(), ErrorCode::Forbidden);
        let err = years
            .delete(&principal(), YEAR)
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
    async fn buat_memvalidasi_semua_field_sekaligus() {
        let fake = manager();
        let years = ManageAcademicYears::new(&fake, &fake);
        for (body, expected) in [
            (
                input("", "", ""),
                pairs(&[
                    ("name", "required"),
                    ("start_date", "required"),
                    ("end_date", "required"),
                ]),
            ),
            (
                input("2026/2028", "2026-13-01", "kemarin"),
                pairs(&[
                    ("name", "invalid"),
                    ("start_date", "invalid"),
                    ("end_date", "invalid"),
                ]),
            ),
            (
                input("2026/2027", "2027-06-30", "2026-07-13"),
                pairs(&[("end_date", "invalid")]),
            ),
        ] {
            let err = years
                .create(&principal(), body)
                .await
                .expect_err("tidak sah");
            assert_eq!(fields(&err), expected);
        }
        assert!(fake.created.lock().unwrap().is_empty());

        let created = years
            .create(&principal(), input("2026/2027", "2026-07-13", "2027-06-30"))
            .await
            .expect("dibuat");
        assert_eq!(created.name, "2026/2027");
        let stored = fake.created.lock().unwrap();
        assert_eq!(stored.len(), 1);
        assert_eq!(stored[0].id, created.id);
        assert_eq!(
            stored[0].id.as_uuid().get_version_num(),
            7,
            "UUIDv7 (BE §10.2)"
        );
    }

    #[tokio::test]
    async fn nama_dipakai_menjadi_taken() {
        let fake = Fake {
            name_taken: true,
            ..manager()
        };
        let years = ManageAcademicYears::new(&fake, &fake);
        let err = years
            .create(&principal(), input("2026/2027", "2026-07-13", "2027-06-30"))
            .await
            .expect_err("nama dipakai");
        assert_eq!(fields(&err), pairs(&[("name", "taken")]));
        let err = years
            .update(
                &principal(),
                YEAR,
                UpdateYearInput {
                    name: Some("2025/2026".to_owned()),
                    ..UpdateYearInput::default()
                },
            )
            .await
            .expect_err("nama dipakai");
        assert_eq!(fields(&err), pairs(&[("name", "taken")]));
    }

    #[tokio::test]
    async fn ubah_hanya_field_yang_dikirim_dan_tidak_bisa_menonaktifkan() {
        let fake = manager();
        let years = ManageAcademicYears::new(&fake, &fake);
        let err = years
            .update(
                &principal(),
                YEAR,
                UpdateYearInput {
                    name: Some(String::new()),
                    start_date: Some("2027-01-01".to_owned()),
                    end_date: Some("2026-01-01".to_owned()),
                    is_active: Some(false),
                },
            )
            .await
            .expect_err("tidak sah");
        assert_eq!(
            fields(&err),
            pairs(&[
                ("name", "required"),
                ("end_date", "invalid"),
                ("is_active", "invalid")
            ])
        );
        assert!(fake.patches.lock().unwrap().is_empty());

        years
            .update(
                &principal(),
                YEAR,
                UpdateYearInput {
                    start_date: Some("2026-07-20".to_owned()),
                    is_active: Some(true),
                    ..UpdateYearInput::default()
                },
            )
            .await
            .expect("diubah");
        assert_eq!(
            *fake.patches.lock().unwrap(),
            [AcademicYearPatch {
                name: None,
                start_date: parse_date("2026-07-20"),
                end_date: None,
                activate: true,
            }]
        );
    }

    #[tokio::test]
    async fn tidak_ditemukan_dan_tahun_aktif_tidak_dapat_dihapus() {
        let missing = Fake {
            missing: true,
            ..manager()
        };
        let years = ManageAcademicYears::new(&missing, &missing);
        let err = years
            .update(&principal(), YEAR, UpdateYearInput::default())
            .await
            .expect_err("tidak ada");
        assert_eq!(err.code(), ErrorCode::NotFound);
        let err = years
            .delete(&principal(), YEAR)
            .await
            .expect_err("tidak ada");
        assert_eq!(err.code(), ErrorCode::NotFound);

        let active = Fake {
            active: true,
            ..manager()
        };
        let years = ManageAcademicYears::new(&active, &active);
        let err = years.delete(&principal(), YEAR).await.expect_err("aktif");
        assert_eq!(fields(&err), pairs(&[("is_active", "invalid")]));

        let fake = manager();
        ManageAcademicYears::new(&fake, &fake)
            .delete(&principal(), YEAR)
            .await
            .expect("dihapus");
    }
}
