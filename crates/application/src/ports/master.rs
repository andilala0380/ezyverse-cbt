//! Data master tenant (PRD 6.3). Implementasi di `infrastructure`.

use std::error::Error as StdError;
use std::future::Future;

use domain::master::{
    AcademicYearId, AcademicYearName, AcademicYearPeriod, ClassCode, ClassId, ClassMajor,
    MasterCode, MasterEntity, MasterName, SlotCapacity, SlotName,
};
use domain::tenant::TenantId;
use time::{Date, OffsetDateTime};

/// Galat adapter data master; detailnya hanya untuk log.
#[derive(Debug, thiserror::Error)]
#[error("galat adapter data master")]
pub struct MasterPortError(#[source] pub Box<dyn StdError + Send + Sync>);

impl MasterPortError {
    pub fn new(source: impl Into<Box<dyn StdError + Send + Sync>>) -> Self {
        Self(source.into())
    }
}

/// Satu tahun ajaran yang belum dihapus.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AcademicYear {
    pub id: AcademicYearId,
    pub name: String,
    pub start_date: Date,
    pub end_date: Date,
    pub is_active: bool,
    pub created_at: OffsetDateTime,
    pub updated_at: OffsetDateTime,
}

/// Tahun ajaran baru untuk [`AcademicYearStore::create`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewAcademicYear {
    pub id: AcademicYearId,
    pub name: AcademicYearName,
    pub period: AcademicYearPeriod,
}

/// Perubahan untuk [`AcademicYearStore::update`]; `None` = tidak diubah.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AcademicYearPatch {
    pub name: Option<AcademicYearName>,
    pub start_date: Option<Date>,
    pub end_date: Option<Date>,
    /// Menjadikan tahun ini satu-satunya yang aktif.
    pub activate: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CreateYearOutcome {
    Created(AcademicYear),
    /// Nama sudah dipakai tahun ajaran lain yang belum dihapus.
    NameTaken,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateYearOutcome {
    Updated(AcademicYear),
    NotFound,
    NameTaken,
    /// Tanggal mulai tidak sebelum tanggal selesai setelah digabung dengan nilai tersimpan.
    InvalidPeriod,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeleteYearOutcome {
    Deleted,
    NotFound,
    /// Tahun ajaran aktif tidak dapat dihapus (Q-110).
    Active,
}

/// Perubahan tahun ajaran satu tenant diserialkan, sehingga tepat satu tahun aktif tetap berlaku
/// meski ada pembuatan, aktivasi, atau penghapusan bersamaan (PRD MST-07, Q-110).
pub trait AcademicYearStore: Send + Sync {
    /// Semua tahun ajaran yang belum dihapus, nama menurun (terbaru dulu).
    fn list(
        &self,
        tenant: TenantId,
    ) -> impl Future<Output = Result<Vec<AcademicYear>, MasterPortError>> + Send;

    /// Menyimpan tahun ajaran baru; aktif bila tenant belum punya tahun aktif.
    fn create(
        &self,
        tenant: TenantId,
        year: &NewAcademicYear,
    ) -> impl Future<Output = Result<CreateYearOutcome, MasterPortError>> + Send;

    /// Mengubah tahun ajaran. Dengan `activate`, tahun lain dinonaktifkan dalam transaksi yang sama.
    fn update(
        &self,
        tenant: TenantId,
        id: AcademicYearId,
        patch: &AcademicYearPatch,
    ) -> impl Future<Output = Result<UpdateYearOutcome, MasterPortError>> + Send;

    /// Soft delete (BE §10.5); tahun aktif ditolak.
    fn delete(
        &self,
        tenant: TenantId,
        id: AcademicYearId,
    ) -> impl Future<Output = Result<DeleteYearOutcome, MasterPortError>> + Send;
}

/// Satu kelas yang belum dihapus (PRD MST-04, Q-111).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Class {
    pub id: ClassId,
    /// Sudah dinormalisasi ([`ClassCode`]).
    pub class_code: String,
    pub major: Option<String>,
    pub grade_level: u8,
    pub created_at: OffsetDateTime,
    pub updated_at: OffsetDateTime,
}

/// Kelas baru untuk [`ClassStore::create`]; `grade_level` sudah diperiksa terhadap tingkat tenant.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewClass {
    pub id: ClassId,
    pub code: ClassCode,
    pub major: Option<ClassMajor>,
    pub grade_level: u8,
}

/// Perubahan untuk [`ClassStore::update`]; `None` = tidak diubah.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ClassPatch {
    pub code: Option<ClassCode>,
    /// `Some(None)` mengosongkan jurusan.
    pub major: Option<Option<ClassMajor>>,
    pub grade_level: Option<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CreateClassOutcome {
    Created(Class),
    /// Kode sudah dipakai kelas lain yang belum dihapus.
    CodeTaken,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateClassOutcome {
    Updated(Class),
    NotFound,
    CodeTaken,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeleteClassOutcome {
    Deleted,
    NotFound,
    /// Kelas masih menjadi kelas peserta ujian yang belum dihapus (Q-129).
    InUse,
}

/// Kelas tenant. Keunikan kode dijaga store, sehingga pembuatan bersamaan dengan kode sama hanya
/// berhasil sekali (Q-111).
pub trait ClassStore: Send + Sync {
    /// Tingkat kelas sah tenant (PRD 4.6): `tenant_settings.grade_levels` atau bawaan jenjang.
    fn grade_levels(
        &self,
        tenant: TenantId,
    ) -> impl Future<Output = Result<Vec<u8>, MasterPortError>> + Send;

    /// Semua kelas yang belum dihapus, urut tingkat lalu kode.
    fn list(
        &self,
        tenant: TenantId,
    ) -> impl Future<Output = Result<Vec<Class>, MasterPortError>> + Send;

    fn create(
        &self,
        tenant: TenantId,
        class: &NewClass,
    ) -> impl Future<Output = Result<CreateClassOutcome, MasterPortError>> + Send;

    fn update(
        &self,
        tenant: TenantId,
        id: ClassId,
        patch: &ClassPatch,
    ) -> impl Future<Output = Result<UpdateClassOutcome, MasterPortError>> + Send;

    /// Soft delete (BE §10.5).
    fn delete(
        &self,
        tenant: TenantId,
        id: ClassId,
    ) -> impl Future<Output = Result<DeleteClassOutcome, MasterPortError>> + Send;
}

/// Satu mata pelajaran atau jenis ujian yang belum dihapus (MST-09, Q-112).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodedRecord<E: MasterEntity> {
    pub id: E::Id,
    /// Sudah dinormalisasi ([`MasterCode`]).
    pub code: String,
    pub name: String,
    pub created_at: OffsetDateTime,
    pub updated_at: OffsetDateTime,
}

/// Data baru untuk [`CodedStore::create`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewCodedRecord<E: MasterEntity> {
    pub id: E::Id,
    pub code: MasterCode,
    pub name: MasterName,
}

/// Perubahan untuk [`CodedStore::update`]; `None` = tidak diubah.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CodedPatch {
    pub code: Option<MasterCode>,
    pub name: Option<MasterName>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CreateCodedOutcome<E: MasterEntity> {
    Created(CodedRecord<E>),
    /// Kode sudah dipakai data lain yang belum dihapus.
    CodeTaken,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateCodedOutcome<E: MasterEntity> {
    Updated(CodedRecord<E>),
    NotFound,
    CodeTaken,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeleteCodedOutcome {
    Deleted,
    NotFound,
    /// Masih dipakai paket soal yang belum dihapus (F1-05.1, Q-125).
    InUse,
}

/// Mata pelajaran atau jenis ujian tenant. Keunikan kode dijaga store, sehingga pembuatan
/// bersamaan dengan kode sama hanya berhasil sekali (Q-112).
pub trait CodedStore<E: MasterEntity>: Send + Sync {
    /// Semua yang belum dihapus, urut kode.
    fn list(
        &self,
        tenant: TenantId,
    ) -> impl Future<Output = Result<Vec<CodedRecord<E>>, MasterPortError>> + Send;

    fn create(
        &self,
        tenant: TenantId,
        record: &NewCodedRecord<E>,
    ) -> impl Future<Output = Result<CreateCodedOutcome<E>, MasterPortError>> + Send;

    fn update(
        &self,
        tenant: TenantId,
        id: E::Id,
        patch: &CodedPatch,
    ) -> impl Future<Output = Result<UpdateCodedOutcome<E>, MasterPortError>> + Send;

    /// Soft delete (BE §10.5).
    fn delete(
        &self,
        tenant: TenantId,
        id: E::Id,
    ) -> impl Future<Output = Result<DeleteCodedOutcome, MasterPortError>> + Send;
}

/// Satu sesi atau ruang ujian yang belum dihapus (MST-06, Q-113).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SlotRecord<E: MasterEntity> {
    pub id: E::Id,
    pub name: String,
    pub capacity: Option<SlotCapacity>,
    pub created_at: OffsetDateTime,
    pub updated_at: OffsetDateTime,
}

/// Data baru untuk [`SlotStore::create`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewSlotRecord<E: MasterEntity> {
    pub id: E::Id,
    pub name: SlotName,
    pub capacity: Option<SlotCapacity>,
}

/// Perubahan untuk [`SlotStore::update`]; `None` = tidak diubah, `Some(None)` mengosongkan
/// kapasitas.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SlotPatch {
    pub name: Option<SlotName>,
    pub capacity: Option<Option<SlotCapacity>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CreateSlotOutcome<E: MasterEntity> {
    Created(SlotRecord<E>),
    /// Nama sudah dipakai data lain yang belum dihapus, tanpa membedakan huruf besar/kecil.
    NameTaken,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateSlotOutcome<E: MasterEntity> {
    Updated(SlotRecord<E>),
    NotFound,
    NameTaken,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeleteSlotOutcome {
    Deleted,
    NotFound,
    /// Sesi masih dijadwalkan di ujian yang belum dihapus (Q-129); ruang tidak pernah.
    InUse,
}

/// Sesi atau ruang ujian tenant. Keunikan nama dijaga store, sehingga pembuatan bersamaan dengan
/// nama sama hanya berhasil sekali (Q-113).
pub trait SlotStore<E: MasterEntity>: Send + Sync {
    /// Semua yang belum dihapus, urut alami menurut nama ("Sesi 2" sebelum "Sesi 10").
    fn list(
        &self,
        tenant: TenantId,
    ) -> impl Future<Output = Result<Vec<SlotRecord<E>>, MasterPortError>> + Send;

    fn create(
        &self,
        tenant: TenantId,
        record: &NewSlotRecord<E>,
    ) -> impl Future<Output = Result<CreateSlotOutcome<E>, MasterPortError>> + Send;

    fn update(
        &self,
        tenant: TenantId,
        id: E::Id,
        patch: &SlotPatch,
    ) -> impl Future<Output = Result<UpdateSlotOutcome<E>, MasterPortError>> + Send;

    /// Soft delete (BE §10.5).
    fn delete(
        &self,
        tenant: TenantId,
        id: E::Id,
    ) -> impl Future<Output = Result<DeleteSlotOutcome, MasterPortError>> + Send;
}
