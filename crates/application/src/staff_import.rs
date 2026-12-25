//! Import Excel guru dan staf (PRD MST-08, 3.4; Q-109, Q-143).
//!
//! [`StartStaffImport`] (API): otorisasi `users:manage`, berkas diperiksa seperti import siswa,
//! lalu `access:manage` diperiksa dan hasilnya disimpan di payload job, karena job tidak punya
//! sesi pengguna.
//!
//! [`RunStaffImport`] (worker, job `import_staff`): satu transaksi per baris lewat [`StaffStore`],
//! sehingga batasan RBAC, akun berperan terkunci, dan pencabutan sesi sama dengan
//! `/admin/system-users`. Akun yang sudah ada dicocokkan lewat username; peran dan status aktifnya
//! tidak diubah. Password tidak pernah ditulis ke laporan, audit, atau log.

use std::net::IpAddr;

use domain::authz::RoleAssignmentId;
use domain::authz::catalog::perm;
use domain::authz::constraints::ConstraintCode;
use domain::identity::{UserId, UserRole};
use domain::sheet_import::{
    MAX_IMPORT_BYTES, MAX_IMPORT_ROWS, RowError, RowErrorCode, storage_key,
};
use domain::staff::StaffPassword;
use domain::staff_import::{Column, ImportStaff, RowChecker};
use domain::tenant::TenantId;
use serde_json::{Value, json};
use shared::error::{AppError, DenyReason};
use uuid::Uuid;

use crate::identity::RevocationNotice;
use crate::ports::audit::AuditEntry;
use crate::ports::authz::{Authorizer, Principal, Resource};
use crate::ports::identity::RevocationCache;
use crate::ports::job_runs::{JobRun, JobRunError, JobStatus, TenantJobs};
use crate::ports::platform::{Passwords, PlatformPortError};
use crate::ports::rbac::AssignOutcome;
use crate::ports::realtime::EventPublisher;
use crate::ports::sheets::{SheetError, SheetReader};
use crate::ports::staff::{
    CreateStaffOutcome, NewStaff, StaffPatch, StaffPortError, StaffRefusal, StaffStore,
    StaffUsernameOwner,
};
use crate::ports::storage::{ByteSource, ObjectStorage, StoragePortError};
use crate::sheet_import::{Received, enqueue, job_row_error, receive};
use crate::staff::{create_audit, update_audit};
use crate::upload_job::{DownloadError, Progress, download, remove_object};

/// Jenis job (Q-143).
pub const JOB_KIND: &str = "import_staff";
/// Rute yang ikut di-hash bersama isi berkas (`request_hash`, ADR-0011).
pub const ROUTE: &str = "POST /api/v1/admin/system-users/import";

pub struct StartStaffImport<S, R, J, A> {
    storage: S,
    reader: R,
    jobs: J,
    authorizer: A,
}

impl<S, R, J, A> StartStaffImport<S, R, J, A>
where
    S: ObjectStorage,
    R: SheetReader<Column>,
    J: TenantJobs,
    A: Authorizer,
{
    pub fn new(storage: S, reader: R, jobs: J, authorizer: A) -> Self {
        Self {
            storage,
            reader,
            jobs,
            authorizer,
        }
    }

    /// Langkah pertama: otorisasi `users:manage` pada tenant, sebelum body dibaca.
    pub async fn permit<'a>(
        &'a self,
        who: &'a Principal,
    ) -> Result<StaffImportPermit<'a, S, R, J, A>, AppError> {
        self.authorizer
            .authorize(who, perm::USERS_MANAGE, &Resource::tenant(who.tenant))
            .await?;
        Ok(StaffImportPermit { start: self, who })
    }
}

/// Import yang sudah diotorisasi untuk satu pengguna.
pub struct StaffImportPermit<'a, S, R, J, A> {
    start: &'a StartStaffImport<S, R, J, A>,
    who: &'a Principal,
}

impl<S, R, J, A> StaffImportPermit<'_, S, R, J, A>
where
    S: ObjectStorage,
    R: SheetReader<Column>,
    J: TenantJobs,
    A: Authorizer,
{
    /// Membuat job import dari berkas `body` dengan kunci idempoten `key`; mengembalikan
    /// `job_id`. Kunci yang sama dengan berkas yang sama mengembalikan `job_id` yang sama.
    pub async fn start<B: ByteSource>(self, key: Uuid, body: B) -> Result<Uuid, AppError> {
        let StartStaffImport {
            storage,
            reader,
            jobs,
            authorizer,
        } = self.start;
        let sheet = match receive(reader, jobs, self.who, ROUTE, key, body).await? {
            Received::Replayed(id) => return Ok(id),
            Received::New(sheet) => sheet,
        };
        let locked_allowed = match authorizer
            .authorize(
                self.who,
                perm::ACCESS_MANAGE,
                &Resource::tenant(self.who.tenant),
            )
            .await
        {
            Ok(()) => true,
            Err(AppError::Forbidden {
                reason: DenyReason::Forbidden,
                ..
            }) => false,
            Err(error) => return Err(error),
        };
        let payload = json!({
            "ip": self.who.client_ip.to_string(),
            "locked_allowed": locked_allowed,
        });
        enqueue(storage, jobs, self.who, JOB_KIND, payload, sheet).await
    }
}

/// Galat yang menghentikan job; pesannya disimpan di `jobs.last_error`, tanpa data staf.
#[derive(Debug, thiserror::Error)]
pub enum StaffImportFailure {
    #[error("job import tanpa tenant")]
    NoTenant,
    #[error("payload job import tidak sah")]
    BadPayload,
    #[error("berkas import tidak ada di object storage")]
    MissingFile,
    #[error("berkas import di object storage melebihi batas ukuran")]
    FileTooLarge,
    #[error("berkas import tidak terbaca: {0}")]
    Sheet(#[source] SheetError),
    /// Penolakan penugasan peran yang bukan batasan, mis. peran sistem hilang.
    #[error("penugasan peran awal gagal: {0:?}")]
    Assignment(AssignOutcome),
    #[error("password gagal di-hash")]
    Hash(#[source] PlatformPortError),
    #[error(transparent)]
    Storage(#[from] StoragePortError),
    #[error(transparent)]
    Staff(#[from] StaffPortError),
    #[error(transparent)]
    Jobs(#[from] JobRunError),
}

impl From<DownloadError> for StaffImportFailure {
    fn from(error: DownloadError) -> Self {
        match error {
            DownloadError::Missing => Self::MissingFile,
            DownloadError::TooLarge => Self::FileTooLarge,
            DownloadError::Storage(error) => Self::Storage(error),
        }
    }
}

/// Pengimpor, dari `job_runs` dan payload job.
struct Importer {
    job: Uuid,
    user: UserId,
    ip: IpAddr,
    /// `access:manage` saat berkas diunggah (Q-143).
    locked_allowed: bool,
}

impl Importer {
    fn new(run: &JobRun, payload: &Value) -> Option<Self> {
        Some(Self {
            job: run.id,
            user: run.created_by,
            ip: payload.get("ip")?.as_str()?.parse().ok()?,
            locked_allowed: payload.get("locked_allowed")?.as_bool()?,
        })
    }

    fn tag(&self, mut entry: AuditEntry) -> AuditEntry {
        entry
            .details
            .insert("import_job_id".to_owned(), json!(self.job.to_string()));
        entry
    }
}

/// Hasil penyimpanan satu baris yang sah.
enum Saved {
    Created,
    Updated,
    Rejected(Vec<(Column, RowErrorCode)>),
}

fn reject(field: Column, code: RowErrorCode) -> Saved {
    Saved::Rejected(vec![(field, code)])
}

pub struct RunStaffImport<S, R, J, T, H, V, P> {
    storage: S,
    reader: R,
    jobs: J,
    staff: T,
    passwords: H,
    notice: RevocationNotice<V, P>,
    publisher: P,
}

impl<S, R, J, T, H, V, P> RunStaffImport<S, R, J, T, H, V, P>
where
    S: ObjectStorage,
    R: SheetReader<Column>,
    J: TenantJobs,
    T: StaffStore,
    H: Passwords,
    V: RevocationCache,
    P: EventPublisher,
{
    pub fn new(
        storage: S,
        reader: R,
        jobs: J,
        staff: T,
        passwords: H,
        notice: RevocationNotice<V, P>,
        publisher: P,
    ) -> Self {
        Self {
            storage,
            reader,
            jobs,
            staff,
            passwords,
            notice,
            publisher,
        }
    }

    /// Menjalankan job `id` milik `tenant`. Job yang sudah tidak `queued` dilewati.
    pub async fn run(
        &self,
        tenant: Option<TenantId>,
        id: Uuid,
        payload: &Value,
    ) -> Result<(), StaffImportFailure> {
        let tenant = tenant.ok_or(StaffImportFailure::NoTenant)?;
        let object = storage_key(tenant, id);
        let Some(run) = self.jobs.begin(tenant, id).await? else {
            tracing::warn!(job_id = %id, "job import tidak lagi menunggu; dilewati");
            remove_object(&self.storage, &object).await;
            return Ok(());
        };
        let mut progress = Progress::new(JOB_KIND, &run);
        progress
            .publish(&self.publisher, tenant, JobStatus::Running)
            .await;
        let result = self
            .process(tenant, &object, &run, payload, &mut progress)
            .await;
        let status = match result {
            Ok(()) => JobStatus::Succeeded,
            Err(_) => JobStatus::Failed,
        };
        let recorded = progress
            .flush(&self.jobs, &self.publisher, tenant, status)
            .await;
        remove_object(&self.storage, &object).await;
        result?;
        Ok(recorded?)
    }

    /// Job yang ditinggalkan worker yang mati: ditandai `failed` dan berkasnya dihapus.
    pub async fn abandon(
        &self,
        tenant: Option<TenantId>,
        id: Uuid,
    ) -> Result<(), StaffImportFailure> {
        let tenant = tenant.ok_or(StaffImportFailure::NoTenant)?;
        if let Some(run) = self.jobs.abandon(tenant, id).await? {
            Progress::new(JOB_KIND, &run)
                .publish(&self.publisher, tenant, JobStatus::Failed)
                .await;
        }
        remove_object(&self.storage, &storage_key(tenant, id)).await;
        Ok(())
    }

    async fn process(
        &self,
        tenant: TenantId,
        object: &str,
        run: &JobRun,
        payload: &Value,
        progress: &mut Progress,
    ) -> Result<(), StaffImportFailure> {
        let importer = Importer::new(run, payload).ok_or(StaffImportFailure::BadPayload)?;
        let bytes = download(&self.storage, object, MAX_IMPORT_BYTES).await?;
        let rows = self
            .reader
            .read(bytes, MAX_IMPORT_ROWS)
            .await
            .map_err(StaffImportFailure::Sheet)?;
        progress.total = u32::try_from(rows.len()).unwrap_or(u32::MAX);
        let mut checker = RowChecker::default();
        for row in &rows {
            match checker.check(row) {
                Err(errors) => progress.reject(errors.iter().map(job_row_error)),
                Ok(staff) => match self.save(tenant, &importer, staff).await? {
                    Saved::Created => progress.counts.created += 1,
                    Saved::Updated => progress.counts.updated += 1,
                    Saved::Rejected(errors) => {
                        progress.reject(errors.into_iter().map(|(field, code)| {
                            job_row_error(&RowError {
                                row: row.number,
                                field,
                                code,
                            })
                        }));
                    }
                },
            }
            progress.counts.processed += 1;
            if progress.due() {
                progress
                    .flush(&self.jobs, &self.publisher, tenant, JobStatus::Running)
                    .await?;
            }
        }
        Ok(())
    }

    /// Upsert satu baris yang sah berdasarkan username (Q-143).
    async fn save(
        &self,
        tenant: TenantId,
        importer: &Importer,
        staff: ImportStaff,
    ) -> Result<Saved, StaffImportFailure> {
        match self.staff.username_owner(tenant, &staff.username).await? {
            StaffUsernameOwner::Student => Ok(reject(Column::Username, RowErrorCode::RoleConflict)),
            StaffUsernameOwner::DeletedStaff => Ok(reject(Column::Username, RowErrorCode::Taken)),
            StaffUsernameOwner::Staff { role, .. }
                if staff.role.is_some_and(|wanted| wanted != role) =>
            {
                Ok(reject(Column::Peran, RowErrorCode::RoleChangeNotAllowed))
            }
            StaffUsernameOwner::Staff { id, .. } => self.update(tenant, importer, id, staff).await,
            StaffUsernameOwner::Nobody => self.create(tenant, importer, staff).await,
        }
    }

    async fn create(
        &self,
        tenant: TenantId,
        importer: &Importer,
        staff: ImportStaff,
    ) -> Result<Saved, StaffImportFailure> {
        let (role, password) = match (staff.role, staff.password) {
            (Some(role), Some(password)) => (role, password),
            (role, password) => {
                let missing = [
                    (Column::Peran, role.is_none()),
                    (Column::Password, password.is_none()),
                ];
                return Ok(Saved::Rejected(
                    missing
                        .into_iter()
                        .filter(|(_, empty)| *empty)
                        .map(|(field, _)| (field, RowErrorCode::Required))
                        .collect(),
                ));
            }
        };
        if role == UserRole::AdminSekolah && !importer.locked_allowed {
            return Ok(reject(Column::Peran, RowErrorCode::Forbidden));
        }
        let new = NewStaff {
            id: UserId::from_uuid(Uuid::now_v7()),
            username: staff.username,
            name: staff.name,
            role,
            password_hash: self.hash(password).await?,
            assignment: RoleAssignmentId::from_uuid(Uuid::now_v7()),
            created_by: importer.user,
            ip: importer.ip,
        };
        let entry = importer.tag(create_audit(&new));
        match self.staff.create(tenant, &new, &entry).await? {
            CreateStaffOutcome::Created(_) => Ok(Saved::Created),
            CreateStaffOutcome::UsernameTaken => Ok(reject(Column::Username, RowErrorCode::Taken)),
            CreateStaffOutcome::NotAssigned(outcome) => match constraint(&outcome) {
                Some(code) => Ok(reject(Column::Peran, RowErrorCode::Constraint(code))),
                None => Err(StaffImportFailure::Assignment(outcome)),
            },
        }
    }

    async fn update(
        &self,
        tenant: TenantId,
        importer: &Importer,
        id: UserId,
        staff: ImportStaff,
    ) -> Result<Saved, StaffImportFailure> {
        let password_hash = match staff.password {
            Some(password) => Some(self.hash(password).await?),
            None => None,
        };
        let patch = StaffPatch {
            name: Some(staff.name),
            active: None,
            password_hash,
        };
        let entry = importer.tag(update_audit(importer.user, importer.ip, id, &patch));
        let outcome = self
            .staff
            .update(tenant, id, &patch, importer.locked_allowed, &entry)
            .await?;
        Ok(match outcome {
            Ok(updated) => {
                self.notice.send(tenant, id, &updated.revoked).await;
                Saved::Updated
            }
            // Dihapus di antara pemeriksaan dan penulisan.
            Err(StaffRefusal::NotFound) => reject(Column::Username, RowErrorCode::Taken),
            Err(StaffRefusal::LockedRole) => reject(Column::Username, RowErrorCode::Forbidden),
            Err(StaffRefusal::Constraint(code)) => {
                reject(Column::Username, RowErrorCode::Constraint(code))
            }
        })
    }

    async fn hash(&self, password: StaffPassword) -> Result<String, StaffImportFailure> {
        self.passwords
            .hash(password.into_inner())
            .await
            .map_err(StaffImportFailure::Hash)
    }
}

/// Batasan RBAC yang menolak penugasan peran awal bercakupan `tenant`; `None` = bukan batasan,
/// melainkan data yang tidak konsisten.
fn constraint(outcome: &AssignOutcome) -> Option<ConstraintCode> {
    match outcome {
        AssignOutcome::Ssd { .. } => Some(ConstraintCode::SsdStudentStaff),
        AssignOutcome::MaxActive => Some(ConstraintCode::CardinalityMaxActive),
        AssignOutcome::NotActiveStaff => Some(ConstraintCode::PrerequisiteActiveStaff),
        _ => None,
    }
}

#[cfg(test)]
mod tests;
