//! Siswa (PRD MST-01, AUTH-10; Q-114). Implementasi di `infrastructure`.

use std::error::Error as StdError;
use std::fmt;
use std::future::Future;
use std::net::IpAddr;

use domain::identity::{UserId, UserStatus};
use domain::master::{ClassId, RoomId, SessionSlotId};
use domain::media::MediaAssetId;
use domain::photo_import::PhotoTargets;
use domain::student::{CardPassword, Nisn, StudentId, StudentName, StudentUsername};
use domain::student_import::{ImportLookups, RawRow};
use domain::tenant::TenantId;
use time::OffsetDateTime;

use crate::ports::storage::NewMediaAsset;

/// Galat adapter siswa; detailnya hanya untuk log.
#[derive(Debug, thiserror::Error)]
#[error("galat adapter siswa")]
pub struct StudentPortError(#[source] pub Box<dyn StdError + Send + Sync>);

impl StudentPortError {
    pub fn new(source: impl Into<Box<dyn StdError + Send + Sync>>) -> Self {
        Self(source.into())
    }
}

/// Satu siswa yang belum dihapus, tanpa password dalam bentuk apa pun.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Student {
    pub id: StudentId,
    pub user_id: UserId,
    pub username: String,
    pub nisn: Option<String>,
    pub name: String,
    pub religion: Option<String>,
    pub class_id: ClassId,
    pub class_code: String,
    pub grade_level: u8,
    pub session_slot_id: Option<SessionSlotId>,
    pub room_id: Option<RoomId>,
    pub status: UserStatus,
    /// Foto siswa (`media_assets` kategori `photos`, Q-121); `None` bila belum ada.
    pub photo_asset_id: Option<MediaAssetId>,
    pub created_at: OffsetDateTime,
    pub updated_at: OffsetDateTime,
}

/// Kunci urut daftar siswa: tingkat dan kode kelas, nama, lalu ID (Q-114).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StudentKey {
    pub grade_level: u8,
    pub class_code: String,
    pub name: String,
    pub id: StudentId,
}

impl Student {
    pub fn key(&self) -> StudentKey {
        StudentKey {
            grade_level: self.grade_level,
            class_code: self.class_code.clone(),
            name: self.name.clone(),
            id: self.id,
        }
    }
}

/// Saringan dan halaman `GET /admin/students` (Q-114).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StudentQuery {
    /// Dicari di nama, username, atau NISN, tanpa membedakan huruf besar/kecil.
    pub search: Option<String>,
    pub class_id: Option<ClassId>,
    pub session_slot_id: Option<SessionSlotId>,
    pub room_id: Option<RoomId>,
    pub after: Option<StudentKey>,
    /// Jumlah baris yang diambil (halaman + 1).
    pub fetch: u32,
}

/// Data baru untuk [`StudentStore::create`]. Password hanya sebagai hash dan ciphertext.
#[derive(Clone, PartialEq, Eq)]
pub struct NewStudent {
    pub id: StudentId,
    pub user_id: UserId,
    pub username: StudentUsername,
    pub nisn: Option<Nisn>,
    pub name: StudentName,
    pub religion: Option<String>,
    pub class_id: ClassId,
    pub session_slot_id: Option<SessionSlotId>,
    pub room_id: Option<RoomId>,
    /// Hash argon2id untuk login (`users.password_hash`).
    pub password_hash: String,
    /// `students.card_password_enc` (BE §8.6).
    pub card_password_enc: Vec<u8>,
    /// Pembuat dan alamatnya, untuk audit penugasan peran `siswa`.
    pub created_by: UserId,
    pub ip: IpAddr,
}

impl fmt::Debug for NewStudent {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("NewStudent")
            .field("id", &self.id)
            .field("user_id", &self.user_id)
            .field("username", &self.username)
            .field("class_id", &self.class_id)
            .finish_non_exhaustive()
    }
}

/// Password Kartu Login baru: hash argon2id dan ciphertext. `Debug` tidak menampilkan isinya.
#[derive(Clone, PartialEq, Eq)]
pub struct SealedCredentials {
    pub password_hash: String,
    pub card_password_enc: Vec<u8>,
}

impl fmt::Debug for SealedCredentials {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SealedCredentials(..)")
    }
}

/// Perubahan untuk [`StudentStore::update`]; `None` = tidak diubah, `Some(None)` mengosongkan.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StudentPatch {
    pub username: Option<StudentUsername>,
    pub nisn: Option<Option<Nisn>>,
    pub name: Option<StudentName>,
    pub religion: Option<Option<String>>,
    pub class_id: Option<ClassId>,
    pub session_slot_id: Option<Option<SessionSlotId>>,
    pub room_id: Option<Option<RoomId>>,
    /// `false` → `inactive`; `true` → `active` hanya dari `inactive` (`blocked_violation` dibuka
    /// lewat jalur lain).
    pub active: Option<bool>,
    /// Password Kartu Login baru (import, Q-115); ciphertext terikat ID siswa yang diubah.
    pub credentials: Option<SealedCredentials>,
}

/// Field yang ditolak penyimpanan: nilai unik sudah dipakai (`taken`) atau rujukan master yang
/// tidak ada atau sudah dihapus (`invalid`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StudentConflict {
    UsernameTaken,
    NisnTaken,
    UnknownClass,
    UnknownSessionSlot,
    UnknownRoom,
}

impl StudentConflict {
    /// `(field, kode)` galat `validation_failed`.
    pub const fn field(self) -> (&'static str, &'static str) {
        match self {
            Self::UsernameTaken => ("username", "taken"),
            Self::NisnTaken => ("nisn", "taken"),
            Self::UnknownClass => ("class_id", "invalid"),
            Self::UnknownSessionSlot => ("session_slot_id", "invalid"),
            Self::UnknownRoom => ("room_id", "invalid"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CreateStudentOutcome {
    Created(Box<Student>),
    Rejected(Vec<StudentConflict>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateStudentOutcome {
    /// `deactivated` bila status akun baru saja menjadi `inactive`; sesinya perlu dicabut.
    Updated {
        student: Box<Student>,
        deactivated: bool,
    },
    NotFound,
    Rejected(Vec<StudentConflict>),
}

/// Pemilik sebuah username di tenant, tanpa membedakan huruf besar/kecil (import, Q-115).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UsernameOwner {
    /// Belum dipakai akun mana pun.
    Nobody,
    /// Siswa yang belum dihapus. `staff_conflict`: akunnya memegang peran yang bersama `siswa`
    /// melanggar SSD aktif (Q-060), diperiksa ulang saat import (PRD 3.4).
    Student {
        id: StudentId,
        user_id: UserId,
        staff_conflict: bool,
    },
    /// Akun siswa yang datanya sudah dihapus; username tetap terpakai (Q-114).
    DeletedStudent,
    /// Akun berperan lain.
    OtherRole,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeleteStudentOutcome {
    /// Akun siswa yang dinonaktifkan; sesinya perlu dicabut.
    Deleted(UserId),
    NotFound,
}

/// Siswa tenant. Keunikan username dan NISN serta keberadaan rujukan master dijaga store di dalam
/// transaksi penulisan.
pub trait StudentStore: Send + Sync {
    /// Daftar agama tenant (`tenant_settings.religions`).
    fn religions(
        &self,
        tenant: TenantId,
    ) -> impl Future<Output = Result<Vec<String>, StudentPortError>> + Send;

    /// Yang belum dihapus, urut [`StudentKey`], paling banyak `query.fetch` baris setelah
    /// `query.after`.
    fn list(
        &self,
        tenant: TenantId,
        query: &StudentQuery,
    ) -> impl Future<Output = Result<Vec<Student>, StudentPortError>> + Send;

    /// Membuat akun `users` peran `siswa`, penugasan peran sistem `siswa` bercakupan tenant (dengan
    /// audit), dan baris `students` dalam satu transaksi.
    fn create(
        &self,
        tenant: TenantId,
        student: &NewStudent,
    ) -> impl Future<Output = Result<CreateStudentOutcome, StudentPortError>> + Send;

    fn update(
        &self,
        tenant: TenantId,
        id: StudentId,
        patch: &StudentPatch,
    ) -> impl Future<Output = Result<UpdateStudentOutcome, StudentPortError>> + Send;

    /// Soft delete (BE §10.5) dan akun dinonaktifkan; username tetap terpakai (Q-114).
    fn delete(
        &self,
        tenant: TenantId,
        id: StudentId,
    ) -> impl Future<Output = Result<DeleteStudentOutcome, StudentPortError>> + Send;

    /// Pemilik `username` (import, Q-115).
    fn username_owner(
        &self,
        tenant: TenantId,
        username: &StudentUsername,
    ) -> impl Future<Output = Result<UsernameOwner, StudentPortError>> + Send;

    /// Agama, kelas, sesi, dan ruang tenant yang belum dihapus, untuk mencocokkan baris import.
    fn import_lookups(
        &self,
        tenant: TenantId,
    ) -> impl Future<Output = Result<ImportLookups, StudentPortError>> + Send;
}

/// Hasil memasang foto siswa.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SetPhotoOutcome {
    Set,
    /// Siswa tidak ada atau sudah dihapus; tidak ada yang ditulis.
    NotFound,
}

/// Foto siswa (PRD MST-03, 8; Q-121).
pub trait StudentPhotos: Send + Sync {
    /// Siswa yang belum dihapus, untuk mencocokkan nama entri ZIP.
    fn photo_targets(
        &self,
        tenant: TenantId,
    ) -> impl Future<Output = Result<PhotoTargets, StudentPortError>> + Send;

    /// Dalam satu transaksi: `photo` dicatat di `media_assets`, dipasang sebagai
    /// `students.photo_asset_id`, dan foto lama di-soft-delete. Objeknya sudah tersimpan.
    fn set_photo(
        &self,
        tenant: TenantId,
        student: StudentId,
        photo: &NewMediaAsset,
    ) -> impl Future<Output = Result<SetPhotoOutcome, StudentPortError>> + Send;
}

/// Galat membaca berkas import.
#[derive(Debug, thiserror::Error)]
pub enum SheetError {
    /// Bukan berkas `.xlsx` yang dapat dibaca, atau tanpa sheet.
    #[error("berkas bukan xlsx yang dapat dibaca")]
    Unreadable(#[source] Box<dyn StdError + Send + Sync>),
    /// Baris data melebihi batas pemanggil.
    #[error("baris data melebihi batas")]
    TooManyRows,
    /// Rasio dekompresi arsip melebihi batas (Q-121); isinya tidak dibaca.
    #[error("rasio dekompresi berkas melebihi batas")]
    CompressionRatio,
    /// Galat lain (mis. tugas pembaca gagal).
    #[error("pembacaan berkas import gagal")]
    Failed(#[source] Box<dyn StdError + Send + Sync>),
}

/// Pembaca berkas import siswa (Q-115): sheet pertama, baris 1 header, hanya kolom yang dikenali
/// [`domain::student_import::Header`]. Baris yang semua selnya kosong dilewati. CPU-berat, sehingga
/// adapter menjalankannya di luar executor async.
pub trait StudentSheetReader: Send + Sync {
    /// Baris data urut nomor baris; `TooManyRows` begitu jumlahnya melewati `max_rows`.
    fn read(
        &self,
        bytes: Vec<u8>,
        max_rows: usize,
    ) -> impl Future<Output = Result<Vec<RawRow>, SheetError>> + Send;
}

/// Pembuatan, hash, dan enkripsi password Kartu Login (AUTH-10, BE §8.2, §8.6).
pub trait CardCredentials: Send + Sync {
    /// Password acak dari sumber acak sistem operasi (Q-114).
    fn generate(&self) -> CardPassword;

    /// Hash argon2id untuk login.
    fn hash(
        &self,
        password: &CardPassword,
    ) -> impl Future<Output = Result<String, StudentPortError>> + Send;

    /// Ciphertext `card_password_enc` dengan DEK tenant dan AAD terikat `student`.
    fn seal(
        &self,
        tenant: TenantId,
        student: StudentId,
        password: &CardPassword,
    ) -> impl Future<Output = Result<Vec<u8>, StudentPortError>> + Send;
}

/// Mencabut semua sesi akun siswa (BE §8.4) setelah akun dinonaktifkan atau dihapus.
pub trait StudentSessions: Send + Sync {
    fn end(
        &self,
        tenant: TenantId,
        user: UserId,
    ) -> impl Future<Output = Result<(), shared::error::AppError>> + Send;
}
