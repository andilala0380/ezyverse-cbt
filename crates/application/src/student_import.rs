//! Import Excel siswa (PRD MST-02, 3.4; Q-115, Q-118, Q-119).
//!
//! [`StartStudentImport`] (API): otorisasi `master:manage`, berkas dibaca paling banyak
//! [`MAX_IMPORT_BYTES`], kunci idempoten diperiksa, berkas dicek (ZIP, `.xlsx` terbaca, paling
//! banyak [`MAX_IMPORT_ROWS`] baris data), disimpan di object storage, lalu `job_runs` + `jobs`
//! dibuat bersama kunci idempoten dalam satu transaksi.
//!
//! [`RunStudentImport`] (worker, job `import_students`): satu transaksi per baris; baris sah
//! disimpan (upsert berdasarkan username), baris gagal dilaporkan `{row, field, code}`. Status siswa
//! yang sudah ada tidak diubah. Progres disimpan di `job_runs` dan disiarkan `job_progress` ke
//! pembuat job paling banyak satu kali per detik (ditambah event akhir). Berkas dihapus setelah job
//! berakhir, berhasil maupun gagal.

use std::time::{Duration, Instant};

use domain::authz::catalog::perm;
use domain::identity::UserId;
use domain::student::{CardPassword, StudentId};
use domain::student_import::{
    Column, ImportStudent, MAX_IMPORT_BYTES, MAX_IMPORT_ROWS, MAX_ROW_ERRORS, RowChecker, RowError,
    RowErrorCode, XLSX_CONTENT_TYPE, is_zip, storage_key,
};
use domain::tenant::TenantId;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use shared::error::{AppError, ConflictCode, FieldError};
use uuid::Uuid;

use crate::media::{FILE_FIELD, file_rejected};
use crate::ports::authz::{Authorizer, Principal, Resource};
use crate::ports::job_runs::{
    IdempotentRequest, JobCounts, JobRowError, JobRun, JobRunError, JobStatus, NewJobRun, Replay,
    StartOutcome, TenantJobs,
};
use crate::ports::realtime::{Event, EventPublisher};
use crate::ports::storage::{ByteSource, ObjectStorage, PutError, StoragePortError, StreamError};
use crate::ports::students::{
    CardCredentials, CreateStudentOutcome, NewStudent, SealedCredentials, SheetError,
    StudentConflict, StudentPatch, StudentPortError, StudentSheetReader, StudentStore,
    UpdateStudentOutcome, UsernameOwner,
};

/// Jenis job (BE §12).
pub const JOB_KIND: &str = "import_students";
/// Rute yang ikut di-hash bersama isi berkas (`request_hash`, ADR-0011).
pub const ROUTE: &str = "POST /api/v1/admin/students/import";
/// Jarak minimum antar-event `job_progress` (Q-115).
pub const PROGRESS_INTERVAL: Duration = Duration::from_secs(1);

impl From<JobRunError> for AppError {
    fn from(err: JobRunError) -> Self {
        AppError::internal(err)
    }
}

fn idempotency_conflict() -> AppError {
    AppError::Conflict {
        code: ConflictCode::IdempotencyConflict,
        details: Value::Null,
    }
}

/// `request_hash` = SHA-256(rute ‖ 0x00 ‖ isi berkas).
pub fn request_hash(route: &str, body: &[u8]) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(route.as_bytes());
    hasher.update([0]);
    hasher.update(body);
    hasher.finalize().into()
}

fn job_id_of(response: &Value) -> Result<Uuid, AppError> {
    response
        .get("job_id")
        .and_then(Value::as_str)
        .and_then(|id| Uuid::parse_str(id).ok())
        .ok_or_else(|| AppError::internal("jawaban idempoten tanpa job_id"))
}

pub struct StartStudentImport<S, R, J, A> {
    storage: S,
    reader: R,
    jobs: J,
    authorizer: A,
}

impl<S, R, J, A> StartStudentImport<S, R, J, A>
where
    S: ObjectStorage,
    R: StudentSheetReader,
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

    /// Langkah pertama: otorisasi `master:manage` pada tenant, sebelum body dibaca.
    pub async fn permit<'a>(
        &'a self,
        who: &'a Principal,
    ) -> Result<ImportPermit<'a, S, R, J, A>, AppError> {
        self.authorizer
            .authorize(who, perm::MASTER_MANAGE, &Resource::tenant(who.tenant))
            .await?;
        Ok(ImportPermit { start: self, who })
    }
}

/// Import yang sudah diotorisasi untuk satu pengguna.
pub struct ImportPermit<'a, S, R, J, A> {
    start: &'a StartStudentImport<S, R, J, A>,
    who: &'a Principal,
}

impl<S, R, J, A> ImportPermit<'_, S, R, J, A>
where
    S: ObjectStorage,
    R: StudentSheetReader,
    J: TenantJobs,
    A: Authorizer,
{
    /// Membuat job import dari berkas `body` dengan kunci idempoten `key`; mengembalikan
    /// `job_id`. Kunci yang sama dengan berkas yang sama mengembalikan `job_id` yang sama.
    pub async fn start<B: ByteSource>(self, key: Uuid, body: B) -> Result<Uuid, AppError> {
        let bytes = read_limited(body).await?;
        let tenant = self.who.tenant;
        let request = IdempotentRequest {
            key,
            user: self.who.user,
            route: ROUTE,
            request_hash: request_hash(ROUTE, &bytes),
        };
        let jobs = &self.start.jobs;
        if let Some(id) = replayed(jobs.replay(tenant, &request).await?)? {
            return Ok(id);
        }
        if !is_zip(&bytes) {
            return Err(file_rejected("type_not_allowed"));
        }
        let rows = match self.start.reader.read(bytes.clone(), MAX_IMPORT_ROWS).await {
            Ok(rows) => rows,
            Err(SheetError::Unreadable(error)) => {
                tracing::debug!(%error, "berkas import tidak terbaca");
                return Err(file_rejected("type_not_allowed"));
            }
            Err(SheetError::TooManyRows) => return Err(file_rejected("too_large")),
            Err(error @ SheetError::Failed(_)) => return Err(AppError::internal(error)),
        };
        let total = u32::try_from(rows.len()).map_err(AppError::internal)?;

        let id = Uuid::now_v7();
        let object = storage_key(tenant, id);
        let storage = &self.start.storage;
        match storage
            .put_stream(&object, XLSX_CONTENT_TYPE, Once(Some(bytes)))
            .await
        {
            Ok(_) => {}
            Err(PutError::Source(error)) => return Err(AppError::internal(error)),
            Err(PutError::Storage(error)) => return Err(error.into()),
        }
        let job = NewJobRun {
            id,
            kind: JOB_KIND,
            created_by: self.who.user,
            total,
            payload: json!({ "ip": self.who.client_ip.to_string() }),
        };
        let response = json!({ "job_id": id.to_string() });
        let outcome = jobs.start(tenant, &request, &job, &response).await;
        match outcome {
            Ok(StartOutcome::Started) => Ok(id),
            Ok(StartOutcome::Replayed(replay)) => {
                remove_object(storage, &object).await;
                replayed(replay)?.ok_or_else(|| AppError::internal("kunci idempoten hilang"))
            }
            Err(error) => {
                remove_object(storage, &object).await;
                Err(error.into())
            }
        }
    }
}

/// `Some(job_id)` untuk request yang diulang; `None` bila kunci belum dipakai.
fn replayed(replay: Replay) -> Result<Option<Uuid>, AppError> {
    match replay {
        Replay::Fresh => Ok(None),
        Replay::Same(response) => job_id_of(&response).map(Some),
        Replay::Conflict => Err(idempotency_conflict()),
    }
}

async fn remove_object<S: ObjectStorage>(storage: &S, key: &str) {
    if let Err(error) = storage.delete(key).await {
        tracing::error!(%key, error = %error, "berkas import yatim gagal dihapus");
    }
}

/// Seluruh berkas, paling banyak [`MAX_IMPORT_BYTES`]; kosong → `required`.
async fn read_limited<B: ByteSource>(mut body: B) -> Result<Vec<u8>, AppError> {
    let mut bytes = Vec::new();
    loop {
        match body.next_chunk().await {
            Ok(Some(chunk)) => {
                bytes.extend_from_slice(&chunk);
                if bytes.len() as u64 > MAX_IMPORT_BYTES {
                    return Err(file_rejected("too_large"));
                }
            }
            Ok(None) => break,
            Err(StreamError::TooLarge) => return Err(file_rejected("too_large")),
            Err(StreamError::Broken(error)) => {
                tracing::debug!(%error, "body import gagal dibaca");
                return Err(AppError::validation(Vec::new()));
            }
        }
    }
    if bytes.is_empty() {
        return Err(AppError::validation(vec![FieldError {
            field: FILE_FIELD.to_owned(),
            code: "required".to_owned(),
        }]));
    }
    Ok(bytes)
}

/// Satu chunk yang sudah ada di memori.
struct Once(Option<Vec<u8>>);

impl ByteSource for Once {
    async fn next_chunk(&mut self) -> Result<Option<Vec<u8>>, StreamError> {
        Ok(self.0.take())
    }
}

/// Galat yang menghentikan job; pesannya disimpan di `jobs.last_error`, tanpa data siswa.
#[derive(Debug, thiserror::Error)]
pub enum ImportFailure {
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
    #[error(transparent)]
    Storage(#[from] StoragePortError),
    #[error(transparent)]
    Students(#[from] StudentPortError),
    #[error(transparent)]
    Jobs(#[from] JobRunError),
}

/// Hasil penyimpanan satu baris yang sah.
enum Saved {
    Created,
    Updated,
    Rejected(Vec<RowError>),
}

pub struct RunStudentImport<S, R, J, T, C, P> {
    storage: S,
    reader: R,
    jobs: J,
    students: T,
    credentials: C,
    publisher: P,
}

impl<S, R, J, T, C, P> RunStudentImport<S, R, J, T, C, P>
where
    S: ObjectStorage,
    R: StudentSheetReader,
    J: TenantJobs,
    T: StudentStore,
    C: CardCredentials,
    P: EventPublisher,
{
    pub fn new(storage: S, reader: R, jobs: J, students: T, credentials: C, publisher: P) -> Self {
        Self {
            storage,
            reader,
            jobs,
            students,
            credentials,
            publisher,
        }
    }

    /// Menjalankan job `id` milik `tenant`. Job yang sudah tidak `queued` dilewati.
    pub async fn run(
        &self,
        tenant: Option<TenantId>,
        id: Uuid,
        payload: &Value,
    ) -> Result<(), ImportFailure> {
        let tenant = tenant.ok_or(ImportFailure::NoTenant)?;
        let object = storage_key(tenant, id);
        let Some(run) = self.jobs.begin(tenant, id).await? else {
            tracing::warn!(job_id = %id, "job import tidak lagi menunggu; dilewati");
            remove_object(&self.storage, &object).await;
            return Ok(());
        };
        let mut progress = Progress::new(&run);
        self.publish(tenant, &progress, JobStatus::Running).await;
        let result = self
            .process(tenant, &object, &run, payload, &mut progress)
            .await;
        let status = match result {
            Ok(()) => JobStatus::Succeeded,
            Err(_) => JobStatus::Failed,
        };
        let recorded = self.flush(tenant, &mut progress, status).await;
        remove_object(&self.storage, &object).await;
        result?;
        recorded
    }

    /// Job yang ditinggalkan worker yang mati: ditandai `failed` dan berkasnya dihapus.
    pub async fn abandon(&self, tenant: Option<TenantId>, id: Uuid) -> Result<(), ImportFailure> {
        let tenant = tenant.ok_or(ImportFailure::NoTenant)?;
        if let Some(run) = self.jobs.abandon(tenant, id).await? {
            let progress = Progress::new(&run);
            self.publish(tenant, &progress, JobStatus::Failed).await;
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
    ) -> Result<(), ImportFailure> {
        let ip = payload
            .get("ip")
            .and_then(Value::as_str)
            .and_then(|ip| ip.parse().ok())
            .ok_or(ImportFailure::BadPayload)?;
        let bytes = self.download(object).await?;
        let rows = self
            .reader
            .read(bytes, MAX_IMPORT_ROWS)
            .await
            .map_err(ImportFailure::Sheet)?;
        progress.total = u32::try_from(rows.len()).unwrap_or(u32::MAX);
        let lookups = self.students.import_lookups(tenant).await?;
        let mut checker = RowChecker::default();
        for row in &rows {
            match checker.check(row, &lookups) {
                Err(errors) => progress.reject(&errors),
                Ok(student) => match self.save(tenant, run.created_by, ip, student).await? {
                    Saved::Created => progress.counts.created += 1,
                    Saved::Updated => progress.counts.updated += 1,
                    Saved::Rejected(errors) => progress.reject(&errors),
                },
            }
            progress.counts.processed += 1;
            if progress.due() {
                self.flush(tenant, progress, JobStatus::Running).await?;
            }
        }
        Ok(())
    }

    async fn download(&self, object: &str) -> Result<Vec<u8>, ImportFailure> {
        let mut reader = self
            .storage
            .get_stream(object)
            .await?
            .ok_or(ImportFailure::MissingFile)?;
        let mut bytes = Vec::new();
        loop {
            match reader.next_chunk().await {
                Ok(Some(chunk)) => bytes.extend_from_slice(&chunk),
                Ok(None) => break,
                Err(error) => return Err(StoragePortError::new(error).into()),
            }
            if bytes.len() as u64 > MAX_IMPORT_BYTES {
                return Err(ImportFailure::FileTooLarge);
            }
        }
        Ok(bytes)
    }

    /// Upsert satu baris yang sah berdasarkan username (Q-115).
    async fn save(
        &self,
        tenant: TenantId,
        actor: UserId,
        ip: std::net::IpAddr,
        student: ImportStudent,
    ) -> Result<Saved, ImportFailure> {
        let row = student.row;
        let reject = |code| {
            Saved::Rejected(vec![RowError {
                row,
                field: Column::Username,
                code,
            }])
        };
        match self
            .students
            .username_owner(tenant, &student.username)
            .await?
        {
            UsernameOwner::OtherRole => Ok(reject(RowErrorCode::RoleConflict)),
            UsernameOwner::DeletedStudent => Ok(reject(RowErrorCode::Taken)),
            UsernameOwner::Student {
                staff_conflict: true,
                ..
            } => Ok(reject(RowErrorCode::SsdStudentStaff)),
            UsernameOwner::Student { id, .. } => {
                let credentials = match &student.password {
                    Some(password) => Some(self.seal(tenant, id, password).await?),
                    None => None,
                };
                let patch = StudentPatch {
                    username: None,
                    nisn: student.nisn.map(Some),
                    name: Some(student.name),
                    religion: student.religion.map(Some),
                    class_id: Some(student.class_id),
                    session_slot_id: student.session_slot_id.map(Some),
                    room_id: student.room_id.map(Some),
                    active: None,
                    credentials,
                };
                Ok(match self.students.update(tenant, id, &patch).await? {
                    UpdateStudentOutcome::Updated { .. } => Saved::Updated,
                    // Dihapus di antara pemeriksaan dan penulisan.
                    UpdateStudentOutcome::NotFound => reject(RowErrorCode::Taken),
                    UpdateStudentOutcome::Rejected(conflicts) => {
                        Saved::Rejected(row_errors(row, &conflicts))
                    }
                })
            }
            UsernameOwner::Nobody => {
                let id = StudentId::from_uuid(Uuid::now_v7());
                let password = student
                    .password
                    .unwrap_or_else(|| self.credentials.generate());
                let sealed = self.seal(tenant, id, &password).await?;
                drop(password);
                let new = NewStudent {
                    id,
                    user_id: UserId::from_uuid(Uuid::now_v7()),
                    username: student.username,
                    nisn: student.nisn,
                    name: student.name,
                    religion: student.religion,
                    class_id: student.class_id,
                    session_slot_id: student.session_slot_id,
                    room_id: student.room_id,
                    password_hash: sealed.password_hash,
                    card_password_enc: sealed.card_password_enc,
                    created_by: actor,
                    ip,
                };
                Ok(match self.students.create(tenant, &new).await? {
                    CreateStudentOutcome::Created(_) => Saved::Created,
                    CreateStudentOutcome::Rejected(conflicts) => {
                        Saved::Rejected(row_errors(row, &conflicts))
                    }
                })
            }
        }
    }

    async fn seal(
        &self,
        tenant: TenantId,
        id: StudentId,
        password: &CardPassword,
    ) -> Result<SealedCredentials, StudentPortError> {
        Ok(SealedCredentials {
            password_hash: self.credentials.hash(password).await?,
            card_password_enc: self.credentials.seal(tenant, id, password).await?,
        })
    }

    async fn flush(
        &self,
        tenant: TenantId,
        progress: &mut Progress,
        status: JobStatus,
    ) -> Result<(), ImportFailure> {
        let errors = std::mem::take(&mut progress.pending);
        self.jobs
            .record(tenant, progress.id, status, progress.counts, &errors)
            .await?;
        self.publish(tenant, progress, status).await;
        Ok(())
    }

    async fn publish(&self, tenant: TenantId, progress: &Progress, status: JobStatus) {
        let event = Event::JobProgress {
            user: progress.owner,
            job: progress.id,
            kind: JOB_KIND,
            status: status.as_str(),
            processed: progress.counts.processed,
            total: progress.total,
        };
        self.publisher.publish(tenant, &event).await;
    }
}

/// Bentrokan penyimpanan sebagai galat baris, dengan nama kolom berkas.
fn row_errors(row: u32, conflicts: &[StudentConflict]) -> Vec<RowError> {
    conflicts
        .iter()
        .map(|conflict| {
            let (field, code) = match conflict {
                StudentConflict::UsernameTaken => (Column::Username, RowErrorCode::Taken),
                StudentConflict::NisnTaken => (Column::Nisn, RowErrorCode::Taken),
                StudentConflict::UnknownClass => (Column::Kelas, RowErrorCode::Invalid),
                StudentConflict::UnknownSessionSlot => (Column::Sesi, RowErrorCode::Invalid),
                StudentConflict::UnknownRoom => (Column::Ruang, RowErrorCode::Invalid),
            };
            RowError { row, field, code }
        })
        .collect()
}

/// Laporan galat sebagai entri `job_runs.errors`.
pub fn job_row_error(error: &RowError) -> JobRowError {
    JobRowError {
        row: error.row,
        field: error.field.as_str().to_owned(),
        code: error.code.code().to_owned(),
        constraint: error.code.constraint().map(str::to_owned),
    }
}

/// Angka dan galat yang belum disimpan; event digabung per [`PROGRESS_INTERVAL`].
struct Progress {
    id: Uuid,
    owner: UserId,
    total: u32,
    counts: JobCounts,
    /// Galat yang belum disimpan ke `job_runs`.
    pending: Vec<JobRowError>,
    /// Jumlah galat yang sudah atau akan disimpan; berhenti di [`MAX_ROW_ERRORS`].
    reported: usize,
    last_flush: Instant,
}

impl Progress {
    fn new(run: &JobRun) -> Self {
        Self {
            id: run.id,
            owner: run.created_by,
            total: run.total,
            counts: run.counts,
            pending: Vec::new(),
            reported: run.errors.len(),
            last_flush: Instant::now(),
        }
    }

    fn reject(&mut self, errors: &[RowError]) {
        self.counts.failed += 1;
        for error in errors {
            if self.reported >= MAX_ROW_ERRORS {
                break;
            }
            self.pending.push(job_row_error(error));
            self.reported += 1;
        }
    }

    /// `true` paling banyak sekali per [`PROGRESS_INTERVAL`].
    fn due(&mut self) -> bool {
        if self.last_flush.elapsed() < PROGRESS_INTERVAL {
            return false;
        }
        self.last_flush = Instant::now();
        true
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::net::{IpAddr, Ipv4Addr};
    use std::sync::Mutex;

    use domain::identity::SessionId;
    use domain::master::ClassId;
    use domain::student::StudentUsername;
    use domain::student_import::{Cell, ImportLookups, RawRow};
    use shared::error::{DenyReason, ErrorCode};
    use time::OffsetDateTime;

    use super::*;
    use crate::ports::authz::{Action, EffectivePermissions};
    use crate::ports::storage::ObjectInfo;
    use crate::ports::students::{DeleteStudentOutcome, Student, StudentQuery};

    const TENANT: TenantId = TenantId::from_uuid(Uuid::from_u128(1));
    const ADMIN: UserId = UserId::from_uuid(Uuid::from_u128(2));
    const CLASS: ClassId = ClassId::from_uuid(Uuid::from_u128(3));
    const EXISTING: StudentId = StudentId::from_uuid(Uuid::from_u128(4));
    const JOB: Uuid = Uuid::from_u128(5);
    const KEY: Uuid = Uuid::from_u128(6);
    const XLSX: &[u8] = b"PK\x03\x04isi-berkas-uji";

    fn principal() -> Principal {
        Principal {
            tenant: TENANT,
            user: ADMIN,
            session: SessionId::from_uuid(Uuid::from_u128(7)),
            impersonating: false,
            client_ip: IpAddr::V4(Ipv4Addr::new(10, 0, 0, 9)),
        }
    }

    fn row(number: u32, cells: &[(Column, &str)]) -> RawRow {
        let mut row = RawRow::new(number);
        for (column, text) in cells {
            row.set(*column, Cell::from_text(text));
        }
        row
    }

    fn valid(number: u32, username: &str) -> RawRow {
        row(
            number,
            &[
                (Column::Username, username),
                (Column::Nama, "Siswa Uji"),
                (Column::Kelas, "X-IPA-1"),
            ],
        )
    }

    fn run_row(status: JobStatus) -> JobRun {
        JobRun {
            id: JOB,
            kind: JOB_KIND.to_owned(),
            created_by: ADMIN,
            status,
            total: 0,
            counts: JobCounts::default(),
            errors: Vec::new(),
            created_at: OffsetDateTime::UNIX_EPOCH,
            updated_at: OffsetDateTime::UNIX_EPOCH,
        }
    }

    #[derive(Default)]
    struct Fake {
        deny: bool,
        rows: Vec<RawRow>,
        sheet_error: Option<fn() -> SheetError>,
        replay: Option<Replay>,
        start_outcome: Option<StartOutcome>,
        begin_none: bool,
        owners: HashMap<String, UsernameOwner>,
        create_conflicts: Vec<StudentConflict>,
        fail_lookups: bool,
        file: Option<Vec<u8>>,
        objects: Mutex<Vec<(String, Vec<u8>)>>,
        deleted: Mutex<Vec<String>>,
        started: Mutex<Vec<(IdempotentRequest, NewJobRun, Value)>>,
        records: Mutex<Vec<(JobStatus, JobCounts, Vec<JobRowError>)>>,
        created: Mutex<Vec<NewStudent>>,
        patches: Mutex<Vec<(StudentId, StudentPatch)>>,
        sealed: Mutex<Vec<(StudentId, String)>>,
        events: Mutex<Vec<Event>>,
        read_calls: Mutex<usize>,
    }

    impl Authorizer for &Fake {
        async fn authorize(
            &self,
            _: &Principal,
            action: Action,
            _: &Resource,
        ) -> Result<(), AppError> {
            assert_eq!(action.key, "master:manage");
            if self.deny {
                Err(AppError::Forbidden {
                    reason: DenyReason::Forbidden,
                    details: Value::Null,
                })
            } else {
                Ok(())
            }
        }

        async fn effective_permissions(
            &self,
            _: &Principal,
        ) -> Result<EffectivePermissions, AppError> {
            Err(AppError::internal("tidak dipakai"))
        }
    }

    impl StudentSheetReader for &Fake {
        async fn read(&self, _: Vec<u8>, max_rows: usize) -> Result<Vec<RawRow>, SheetError> {
            assert_eq!(max_rows, MAX_IMPORT_ROWS);
            *self.read_calls.lock().unwrap() += 1;
            match self.sheet_error {
                Some(error) => Err(error()),
                None => Ok(self.rows.clone()),
            }
        }
    }

    struct Bytes(Option<Vec<u8>>);

    impl ByteSource for Bytes {
        async fn next_chunk(&mut self) -> Result<Option<Vec<u8>>, StreamError> {
            Ok(self.0.take())
        }
    }

    impl ObjectStorage for &Fake {
        type Reader = Bytes;

        async fn put_stream<B: ByteSource>(
            &self,
            key: &str,
            content_type: &str,
            mut body: B,
        ) -> Result<u64, PutError> {
            assert_eq!(content_type, XLSX_CONTENT_TYPE);
            let mut data = Vec::new();
            while let Some(chunk) = body.next_chunk().await.map_err(PutError::Source)? {
                data.extend_from_slice(&chunk);
            }
            let size = data.len() as u64;
            self.objects.lock().unwrap().push((key.to_owned(), data));
            Ok(size)
        }

        async fn get_stream(&self, _: &str) -> Result<Option<Bytes>, StoragePortError> {
            Ok(self.file.clone().map(|file| Bytes(Some(file))))
        }

        async fn delete(&self, key: &str) -> Result<(), StoragePortError> {
            self.deleted.lock().unwrap().push(key.to_owned());
            Ok(())
        }

        async fn head(&self, _: &str) -> Result<Option<ObjectInfo>, StoragePortError> {
            Ok(None)
        }
    }

    impl TenantJobs for &Fake {
        async fn replay(
            &self,
            tenant: TenantId,
            _: &IdempotentRequest,
        ) -> Result<Replay, JobRunError> {
            assert_eq!(tenant, TENANT);
            Ok(self.replay.clone().unwrap_or(Replay::Fresh))
        }

        async fn start(
            &self,
            _: TenantId,
            request: &IdempotentRequest,
            job: &NewJobRun,
            response: &Value,
        ) -> Result<StartOutcome, JobRunError> {
            self.started
                .lock()
                .unwrap()
                .push((request.clone(), job.clone(), response.clone()));
            Ok(self.start_outcome.clone().unwrap_or(StartOutcome::Started))
        }

        async fn begin(&self, _: TenantId, id: Uuid) -> Result<Option<JobRun>, JobRunError> {
            assert_eq!(id, JOB);
            Ok((!self.begin_none).then(|| run_row(JobStatus::Running)))
        }

        async fn record(
            &self,
            _: TenantId,
            _: Uuid,
            status: JobStatus,
            counts: JobCounts,
            new_errors: &[JobRowError],
        ) -> Result<(), JobRunError> {
            self.records
                .lock()
                .unwrap()
                .push((status, counts, new_errors.to_vec()));
            Ok(())
        }

        async fn abandon(&self, _: TenantId, _: Uuid) -> Result<Option<JobRun>, JobRunError> {
            Ok(Some(run_row(JobStatus::Failed)))
        }

        async fn get(&self, _: TenantId, _: Uuid) -> Result<Option<JobRun>, JobRunError> {
            Err(JobRunError::new("tidak dipakai"))
        }
    }

    impl StudentStore for &Fake {
        async fn religions(&self, _: TenantId) -> Result<Vec<String>, StudentPortError> {
            Ok(Vec::new())
        }

        async fn list(
            &self,
            _: TenantId,
            _: &StudentQuery,
        ) -> Result<Vec<Student>, StudentPortError> {
            Ok(Vec::new())
        }

        async fn create(
            &self,
            _: TenantId,
            student: &NewStudent,
        ) -> Result<CreateStudentOutcome, StudentPortError> {
            if !self.create_conflicts.is_empty() {
                return Ok(CreateStudentOutcome::Rejected(
                    self.create_conflicts.clone(),
                ));
            }
            self.created.lock().unwrap().push(student.clone());
            Ok(created_outcome(student))
        }

        async fn update(
            &self,
            _: TenantId,
            id: StudentId,
            patch: &StudentPatch,
        ) -> Result<UpdateStudentOutcome, StudentPortError> {
            self.patches.lock().unwrap().push((id, patch.clone()));
            Ok(UpdateStudentOutcome::Updated {
                student: Box::new(student_row(id)),
                deactivated: false,
            })
        }

        async fn delete(
            &self,
            _: TenantId,
            _: StudentId,
        ) -> Result<DeleteStudentOutcome, StudentPortError> {
            Ok(DeleteStudentOutcome::NotFound)
        }

        async fn username_owner(
            &self,
            _: TenantId,
            username: &StudentUsername,
        ) -> Result<UsernameOwner, StudentPortError> {
            Ok(self
                .owners
                .get(username.as_str())
                .copied()
                .unwrap_or(UsernameOwner::Nobody))
        }

        async fn import_lookups(&self, _: TenantId) -> Result<ImportLookups, StudentPortError> {
            if self.fail_lookups {
                return Err(StudentPortError::new("database mati"));
            }
            Ok(ImportLookups::new(
                Vec::new(),
                [("X-IPA-1".to_owned(), CLASS)],
                [],
                [],
            ))
        }
    }

    fn student_row(id: StudentId) -> Student {
        Student {
            id,
            user_id: UserId::from_uuid(Uuid::from_u128(99)),
            username: "x".to_owned(),
            nisn: None,
            name: "x".to_owned(),
            religion: None,
            class_id: CLASS,
            class_code: "X-IPA-1".to_owned(),
            grade_level: 10,
            session_slot_id: None,
            room_id: None,
            status: domain::identity::UserStatus::Active,
            created_at: OffsetDateTime::UNIX_EPOCH,
            updated_at: OffsetDateTime::UNIX_EPOCH,
        }
    }

    fn created_outcome(student: &NewStudent) -> CreateStudentOutcome {
        CreateStudentOutcome::Created(Box::new(student_row(student.id)))
    }

    impl CardCredentials for &Fake {
        fn generate(&self) -> CardPassword {
            CardPassword::generate(|_| 0)
        }

        async fn hash(&self, password: &CardPassword) -> Result<String, StudentPortError> {
            Ok(format!("hash:{}", password.expose()))
        }

        async fn seal(
            &self,
            _: TenantId,
            student: StudentId,
            password: &CardPassword,
        ) -> Result<Vec<u8>, StudentPortError> {
            self.sealed
                .lock()
                .unwrap()
                .push((student, password.expose().to_owned()));
            Ok(password.expose().as_bytes().to_vec())
        }
    }

    impl EventPublisher for &Fake {
        async fn publish(&self, tenant: TenantId, event: &Event) {
            assert_eq!(tenant, TENANT);
            self.events.lock().unwrap().push(event.clone());
        }
    }

    async fn start(fake: &Fake, body: &[u8]) -> Result<Uuid, AppError> {
        let who = principal();
        let use_case = StartStudentImport::new(fake, fake, fake, fake);
        let permit = use_case.permit(&who).await?;
        permit.start(KEY, Bytes(Some(body.to_vec()))).await
    }

    fn file_code(error: &AppError) -> Option<String> {
        match error {
            AppError::Validation { fields, .. } => {
                fields.first().map(|f| format!("{}:{}", f.field, f.code))
            }
            _ => None,
        }
    }

    #[tokio::test]
    async fn import_disimpan_lalu_job_dibuat() {
        let fake = Fake {
            rows: vec![valid(2, "ani"), valid(3, "budi")],
            ..Fake::default()
        };
        let id = start(&fake, XLSX).await.expect("job dibuat");
        let objects = fake.objects.lock().unwrap();
        assert_eq!(*objects, [(storage_key(TENANT, id), XLSX.to_vec())]);
        let started = fake.started.lock().unwrap();
        let (request, job, response) = &started[0];
        assert_eq!(request.key, KEY);
        assert_eq!(request.user, ADMIN);
        assert_eq!(request.request_hash, request_hash(ROUTE, XLSX));
        assert_eq!(job.id, id);
        assert_eq!(job.kind, "import_students");
        assert_eq!(job.total, 2);
        assert_eq!(job.payload, json!({ "ip": "10.0.0.9" }));
        assert_eq!(*response, json!({ "job_id": id.to_string() }));
    }

    #[tokio::test]
    async fn kunci_idempoten_diulang_atau_bentrok() {
        let same = Fake {
            replay: Some(Replay::Same(json!({ "job_id": JOB.to_string() }))),
            ..Fake::default()
        };
        assert_eq!(start(&same, XLSX).await.ok(), Some(JOB));
        assert!(same.objects.lock().unwrap().is_empty());
        assert_eq!(*same.read_calls.lock().unwrap(), 0);

        let conflict = Fake {
            replay: Some(Replay::Conflict),
            ..Fake::default()
        };
        let error = start(&conflict, XLSX).await.expect_err("bentrok");
        assert_eq!(error.code(), ErrorCode::IdempotencyConflict);

        // Request lain dengan kunci yang sama menang lebih dulu: berkas kita dihapus.
        let raced = Fake {
            start_outcome: Some(StartOutcome::Replayed(Replay::Same(
                json!({ "job_id": JOB.to_string() }),
            ))),
            ..Fake::default()
        };
        assert_eq!(start(&raced, XLSX).await.ok(), Some(JOB));
        let key = raced.objects.lock().unwrap()[0].0.clone();
        assert_eq!(*raced.deleted.lock().unwrap(), [key]);
    }

    #[tokio::test]
    async fn berkas_ditolak_sebelum_disimpan() {
        let fake = Fake::default();
        let cases: [(&[u8], &str); 2] = [
            (b"", "file:required"),
            (b"%PDF-1.7", "file:type_not_allowed"),
        ];
        for (body, expected) in cases {
            let error = start(&fake, body).await.expect_err("ditolak");
            assert_eq!(file_code(&error).as_deref(), Some(expected));
        }
        let big = vec![0u8; usize::try_from(MAX_IMPORT_BYTES).unwrap() + 1];
        let error = start(&fake, &big).await.expect_err("terlalu besar");
        assert_eq!(file_code(&error).as_deref(), Some("file:too_large"));

        let rows = Fake {
            sheet_error: Some(|| SheetError::TooManyRows),
            ..Fake::default()
        };
        let error = start(&rows, XLSX).await.expect_err("baris kebanyakan");
        assert_eq!(file_code(&error).as_deref(), Some("file:too_large"));
        let unreadable = Fake {
            sheet_error: Some(|| SheetError::Unreadable("rusak".into())),
            ..Fake::default()
        };
        let error = start(&unreadable, XLSX).await.expect_err("tak terbaca");
        assert_eq!(file_code(&error).as_deref(), Some("file:type_not_allowed"));

        assert!(fake.objects.lock().unwrap().is_empty());
        assert!(fake.started.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn tanpa_izin_berhenti_sebelum_body() {
        let fake = Fake {
            deny: true,
            ..Fake::default()
        };
        let error = start(&fake, XLSX).await.expect_err("ditolak");
        assert_eq!(error.code(), ErrorCode::Forbidden);
    }

    fn runner(fake: &Fake) -> RunStudentImport<&Fake, &Fake, &Fake, &Fake, &Fake, &Fake> {
        RunStudentImport::new(fake, fake, fake, fake, fake, fake)
    }

    fn payload() -> Value {
        json!({ "ip": "10.0.0.9" })
    }

    #[tokio::test]
    async fn baris_diupsert_dan_yang_gagal_dilaporkan() {
        let mut with_password = valid(3, "lama");
        with_password.set(Column::Password, Cell::from_text("rahasia9"));
        let fake = Fake {
            file: Some(XLSX.to_vec()),
            rows: vec![
                valid(2, "baru"),
                with_password,
                valid(4, "guru"),
                valid(5, "terhapus"),
                valid(6, "rangkap"),
                row(7, &[(Column::Username, "x")]),
                valid(8, "BARU"),
            ],
            owners: HashMap::from([
                (
                    "lama".to_owned(),
                    UsernameOwner::Student {
                        id: EXISTING,
                        user_id: UserId::from_uuid(Uuid::from_u128(40)),
                        staff_conflict: false,
                    },
                ),
                ("guru".to_owned(), UsernameOwner::OtherRole),
                ("terhapus".to_owned(), UsernameOwner::DeletedStudent),
                (
                    "rangkap".to_owned(),
                    UsernameOwner::Student {
                        id: StudentId::from_uuid(Uuid::from_u128(41)),
                        user_id: UserId::from_uuid(Uuid::from_u128(42)),
                        staff_conflict: true,
                    },
                ),
            ]),
            ..Fake::default()
        };
        runner(&fake)
            .run(Some(TENANT), JOB, &payload())
            .await
            .expect("job selesai");

        let created = fake.created.lock().unwrap();
        assert_eq!(created.len(), 1);
        assert_eq!(created[0].username.as_str(), "baru");
        assert_eq!(created[0].created_by, ADMIN);
        assert_eq!(created[0].ip, IpAddr::V4(Ipv4Addr::new(10, 0, 0, 9)));
        assert_eq!(created[0].password_hash, "hash:AAAAAAAA");

        let patches = fake.patches.lock().unwrap();
        let (id, patch) = &patches[0];
        assert_eq!(*id, EXISTING);
        assert_eq!(patch.username, None);
        assert_eq!(patch.active, None);
        assert_eq!(patch.nisn, None);
        assert_eq!(patch.class_id, Some(CLASS));
        assert_eq!(
            patch.credentials.as_ref().map(|c| c.password_hash.as_str()),
            Some("hash:rahasia9")
        );
        assert!(
            fake.sealed
                .lock()
                .unwrap()
                .contains(&(EXISTING, "rahasia9".to_owned()))
        );

        let records = fake.records.lock().unwrap();
        let (status, counts, _) = records.last().expect("catatan akhir");
        assert_eq!(*status, JobStatus::Succeeded);
        assert_eq!(
            *counts,
            JobCounts {
                processed: 7,
                created: 1,
                updated: 1,
                failed: 5
            }
        );
        let errors: Vec<(u32, &str, &str, Option<&str>)> = records
            .iter()
            .flat_map(|(_, _, errors)| errors)
            .map(|e| {
                (
                    e.row,
                    e.field.as_str(),
                    e.code.as_str(),
                    e.constraint.as_deref(),
                )
            })
            .collect();
        assert_eq!(
            errors,
            [
                (4, "username", "role_conflict", None),
                (5, "username", "taken", None),
                (
                    6,
                    "username",
                    "constraint_violation",
                    Some("ssd_student_staff")
                ),
                (7, "username", "invalid", None),
                (7, "nama", "required", None),
                (7, "kelas", "required", None),
                (8, "username", "duplicate_in_file", None),
            ]
        );
        assert_eq!(*fake.deleted.lock().unwrap(), [storage_key(TENANT, JOB)]);
        let events = fake.events.lock().unwrap();
        assert!(matches!(
            events.first(),
            Some(Event::JobProgress {
                status: "running",
                processed: 0,
                ..
            })
        ));
        assert!(matches!(
            events.last(),
            Some(Event::JobProgress { status: "succeeded", processed: 7, total: 7, user, .. }) if *user == ADMIN
        ));
    }

    #[tokio::test]
    async fn bentrok_penyimpanan_menjadi_galat_baris() {
        let fake = Fake {
            file: Some(XLSX.to_vec()),
            rows: vec![valid(2, "ani")],
            create_conflicts: vec![StudentConflict::NisnTaken],
            ..Fake::default()
        };
        runner(&fake)
            .run(Some(TENANT), JOB, &payload())
            .await
            .expect("job selesai");
        let records = fake.records.lock().unwrap();
        let (_, counts, errors) = records.last().expect("catatan");
        assert_eq!(counts.failed, 1);
        assert_eq!(errors[0].field, "nisn");
        assert_eq!(errors[0].code, "taken");
    }

    #[tokio::test]
    async fn galat_adapter_menggagalkan_job_dan_berkas_dihapus() {
        let fake = Fake {
            file: Some(XLSX.to_vec()),
            rows: vec![valid(2, "ani")],
            fail_lookups: true,
            ..Fake::default()
        };
        let error = runner(&fake)
            .run(Some(TENANT), JOB, &payload())
            .await
            .expect_err("gagal");
        assert!(matches!(error, ImportFailure::Students(_)));
        let last = fake.records.lock().unwrap().last().map(|r| r.0);
        assert_eq!(last, Some(JobStatus::Failed));
        assert_eq!(*fake.deleted.lock().unwrap(), [storage_key(TENANT, JOB)]);

        let missing = Fake::default();
        let error = runner(&missing)
            .run(Some(TENANT), JOB, &payload())
            .await
            .expect_err("tanpa berkas");
        assert!(matches!(error, ImportFailure::MissingFile));
    }

    #[tokio::test]
    async fn job_yang_tidak_menunggu_dilewati() {
        let fake = Fake {
            begin_none: true,
            ..Fake::default()
        };
        runner(&fake)
            .run(Some(TENANT), JOB, &payload())
            .await
            .expect("dilewati");
        assert!(fake.records.lock().unwrap().is_empty());
        assert_eq!(*fake.deleted.lock().unwrap(), [storage_key(TENANT, JOB)]);
        let error = runner(&fake)
            .run(None, JOB, &payload())
            .await
            .expect_err("tanpa tenant");
        assert!(matches!(error, ImportFailure::NoTenant));
    }

    #[tokio::test]
    async fn job_yang_ditinggalkan_ditandai_gagal() {
        let fake = Fake::default();
        runner(&fake)
            .abandon(Some(TENANT), JOB)
            .await
            .expect("ditandai");
        assert!(matches!(
            fake.events.lock().unwrap().as_slice(),
            [Event::JobProgress {
                status: "failed",
                ..
            }]
        ));
        assert_eq!(*fake.deleted.lock().unwrap(), [storage_key(TENANT, JOB)]);
    }

    #[test]
    fn hash_terikat_rute_dan_isi() {
        assert_ne!(request_hash(ROUTE, b"a"), request_hash(ROUTE, b"b"));
        assert_ne!(request_hash("POST /x", b"a"), request_hash(ROUTE, b"a"));
        assert_eq!(request_hash(ROUTE, b"a"), request_hash(ROUTE, b"a"));
    }
}
