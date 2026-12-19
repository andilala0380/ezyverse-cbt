//! Upload ZIP foto siswa massal (PRD MST-03; BE §12, §14; Q-121).
//!
//! [`StartPhotoImport`] (API): otorisasi `master:manage`, ZIP dibaca paling banyak
//! [`MAX_ZIP_BYTES`], kunci idempoten diperiksa, lalu direktori pusat ZIP diperiksa tanpa
//! mendekompresi isinya: bukan ZIP → `type_not_allowed`, lebih dari [`MAX_ZIP_ENTRIES`] entri →
//! `too_large`, rasio dekompresi melewati batas → `compression_ratio`. ZIP disimpan di object
//! storage dan job `import_photos_zip` dibuat; bagian yang sama dengan import siswa ada di
//! [`crate::upload_job`].
//!
//! [`RunPhotoImport`] (worker): entri dicocokkan dengan siswa ([`domain::photo_import::plan`]),
//! lalu diproses satu per satu: dibaca paling banyak `PHOTO_MAX_BYTES` byte, jenisnya diperiksa
//! dari magic bytes, objeknya disimpan dengan nama acak, dan dipasang ke siswa dalam satu transaksi
//! (foto lama di-soft-delete). Entri yang gagal dilaporkan `{row, field, code}`. Bila byte yang
//! benar-benar terdekompresi melewati [`MAX_COMPRESSION_RATIO`] × ukuran ZIP (ukuran di direktori
//! pusat berbohong), job dihentikan.

use std::sync::Arc;

use domain::archive::{MAX_COMPRESSION_RATIO, ratio_exceeded};
use domain::authz::catalog::perm;
use domain::identity::UserId;
use domain::media::{self, MediaAssetId, MediaCategory, MediaFormat};
use domain::photo_import::{
    MAX_ZIP_BYTES, MAX_ZIP_ENTRIES, PhotoErrorCode, PlannedPhoto, ZIP_CONTENT_TYPE, photo_stem,
    plan, storage_key,
};
use domain::student::StudentId;
use domain::student_import::is_zip;
use domain::tenant::TenantId;
use serde_json::json;
use shared::error::AppError;
use uuid::Uuid;

use crate::media::file_rejected;
use crate::ports::archive::{Archive, ArchiveError, ArchiveReader, EntryRead};
use crate::ports::authz::{Authorizer, Principal, Resource};
use crate::ports::job_runs::{
    IdempotentRequest, JobRowError, JobRun, JobRunError, JobStatus, NewJobRun, TenantJobs,
};
use crate::ports::realtime::EventPublisher;
use crate::ports::storage::{ByteSource, NewMediaAsset, ObjectStorage, PutError, StoragePortError};
use crate::ports::students::{SetPhotoOutcome, StudentPhotos, StudentPortError};
use crate::upload_job::{
    Chunks, DownloadError, Progress, download, launch, read_limited, remove_object, replayed,
    request_hash,
};

/// Jenis job (BE §12).
pub const JOB_KIND: &str = "import_photos_zip";
/// Rute yang ikut di-hash bersama isi berkas (`request_hash`, ADR-0011).
pub const ROUTE: &str = "POST /api/v1/admin/students/photos";

pub struct StartPhotoImport<S, Z, J, A> {
    storage: S,
    archives: Z,
    jobs: J,
    authorizer: A,
}

impl<S, Z, J, A> StartPhotoImport<S, Z, J, A>
where
    S: ObjectStorage,
    Z: ArchiveReader,
    J: TenantJobs,
    A: Authorizer,
{
    pub fn new(storage: S, archives: Z, jobs: J, authorizer: A) -> Self {
        Self {
            storage,
            archives,
            jobs,
            authorizer,
        }
    }

    /// Langkah pertama: otorisasi `master:manage` pada tenant, sebelum body dibaca.
    pub async fn permit<'a>(
        &'a self,
        who: &'a Principal,
    ) -> Result<PhotoImportPermit<'a, S, Z, J, A>, AppError> {
        self.authorizer
            .authorize(who, perm::MASTER_MANAGE, &Resource::tenant(who.tenant))
            .await?;
        Ok(PhotoImportPermit { start: self, who })
    }
}

/// Upload foto yang sudah diotorisasi untuk satu pengguna.
pub struct PhotoImportPermit<'a, S, Z, J, A> {
    start: &'a StartPhotoImport<S, Z, J, A>,
    who: &'a Principal,
}

impl<S, Z, J, A> PhotoImportPermit<'_, S, Z, J, A>
where
    S: ObjectStorage,
    Z: ArchiveReader,
    J: TenantJobs,
    A: Authorizer,
{
    /// Membuat job dari ZIP `body` dengan kunci idempoten `key`; mengembalikan `job_id`. Kunci
    /// yang sama dengan berkas yang sama mengembalikan `job_id` yang sama.
    pub async fn start<B: ByteSource>(self, key: Uuid, body: B) -> Result<Uuid, AppError> {
        let bytes = read_limited(body, MAX_ZIP_BYTES).await?;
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
        let bytes: Arc<[u8]> = Arc::from(bytes);
        let total = self.inspect(Arc::clone(&bytes)).await?;

        let id = Uuid::now_v7();
        let job = NewJobRun {
            id,
            kind: JOB_KIND,
            created_by: self.who.user,
            total,
            payload: json!({}),
        };
        launch(
            &self.start.storage,
            jobs,
            tenant,
            &request,
            &job,
            &storage_key(tenant, id),
            ZIP_CONTENT_TYPE,
            Chunks::new(bytes),
        )
        .await
    }

    /// Pemeriksaan direktori pusat; mengembalikan jumlah entri yang akan diproses.
    async fn inspect(&self, bytes: Arc<[u8]>) -> Result<u32, AppError> {
        let size = bytes.len() as u64;
        let archive = match self.start.archives.open(bytes).await {
            Ok(archive) => archive,
            Err(ArchiveError::Unreadable(error)) => {
                tracing::debug!(%error, "zip foto tidak terbaca");
                return Err(file_rejected("type_not_allowed"));
            }
            Err(error @ ArchiveError::Failed(_)) => return Err(AppError::internal(error)),
        };
        let entries = archive.entries();
        if entries.len() > MAX_ZIP_ENTRIES {
            return Err(file_rejected("too_large"));
        }
        if ratio_exceeded(entries, size) {
            return Err(file_rejected("compression_ratio"));
        }
        let photos = entries.iter().filter(|e| photo_stem(e).is_some()).count();
        u32::try_from(photos).map_err(AppError::internal)
    }
}

/// Galat yang menghentikan job; pesannya disimpan di `jobs.last_error`, tanpa data siswa.
#[derive(Debug, thiserror::Error)]
pub enum PhotoImportFailure {
    #[error("job foto tanpa tenant")]
    NoTenant,
    #[error("zip foto tidak ada di object storage")]
    MissingFile,
    #[error("zip foto di object storage melebihi batas ukuran")]
    FileTooLarge,
    #[error("zip foto tidak terbaca: {0}")]
    Archive(#[source] ArchiveError),
    #[error("byte terdekompresi melebihi batas rasio zip foto")]
    CompressionRatio,
    #[error(transparent)]
    Storage(#[from] StoragePortError),
    #[error(transparent)]
    Students(#[from] StudentPortError),
    #[error(transparent)]
    Jobs(#[from] JobRunError),
}

impl From<DownloadError> for PhotoImportFailure {
    fn from(error: DownloadError) -> Self {
        match error {
            DownloadError::Missing => Self::MissingFile,
            DownloadError::TooLarge => Self::FileTooLarge,
            DownloadError::Storage(error) => Self::Storage(error),
        }
    }
}

pub struct RunPhotoImport<S, Z, J, T, P> {
    storage: S,
    archives: Z,
    jobs: J,
    students: T,
    publisher: P,
    /// `PHOTO_MAX_BYTES` (Q-121).
    max_photo_bytes: u64,
}

impl<S, Z, J, T, P> RunPhotoImport<S, Z, J, T, P>
where
    S: ObjectStorage,
    Z: ArchiveReader,
    J: TenantJobs,
    T: StudentPhotos,
    P: EventPublisher,
{
    pub fn new(
        storage: S,
        archives: Z,
        jobs: J,
        students: T,
        publisher: P,
        max_photo_bytes: u64,
    ) -> Self {
        Self {
            storage,
            archives,
            jobs,
            students,
            publisher,
            max_photo_bytes,
        }
    }

    /// Menjalankan job `id` milik `tenant`. Job yang sudah tidak `queued` dilewati.
    pub async fn run(&self, tenant: Option<TenantId>, id: Uuid) -> Result<(), PhotoImportFailure> {
        let tenant = tenant.ok_or(PhotoImportFailure::NoTenant)?;
        let object = storage_key(tenant, id);
        let Some(run) = self.jobs.begin(tenant, id).await? else {
            tracing::warn!(job_id = %id, "job foto tidak lagi menunggu; dilewati");
            remove_object(&self.storage, &object).await;
            return Ok(());
        };
        let mut progress = Progress::new(JOB_KIND, &run);
        progress
            .publish(&self.publisher, tenant, JobStatus::Running)
            .await;
        let result = self.process(tenant, &object, &run, &mut progress).await;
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

    /// Job yang ditinggalkan worker yang mati: ditandai `failed` dan ZIP-nya dihapus.
    pub async fn abandon(
        &self,
        tenant: Option<TenantId>,
        id: Uuid,
    ) -> Result<(), PhotoImportFailure> {
        let tenant = tenant.ok_or(PhotoImportFailure::NoTenant)?;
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
        progress: &mut Progress,
    ) -> Result<(), PhotoImportFailure> {
        let bytes: Arc<[u8]> = Arc::from(download(&self.storage, object, MAX_ZIP_BYTES).await?);
        let budget = u128::from(bytes.len() as u64) * u128::from(MAX_COMPRESSION_RATIO);
        let archive = self
            .archives
            .open(bytes)
            .await
            .map_err(PhotoImportFailure::Archive)?;
        let targets = self.students.photo_targets(tenant).await?;
        let planned = plan(archive.entries(), &targets);
        progress.total = u32::try_from(planned.len()).unwrap_or(u32::MAX);
        let mut inflated: u128 = 0;
        for photo in &planned {
            let outcome = match photo.target {
                Err(code) => Err(code),
                Ok(student) => {
                    let read = archive
                        .read(photo.index, self.max_photo_bytes)
                        .await
                        .map_err(PhotoImportFailure::Archive)?;
                    inflated += match &read {
                        EntryRead::Data(data) => data.len() as u128,
                        EntryRead::TooLarge => u128::from(self.max_photo_bytes) + 1,
                        EntryRead::Unreadable => 0,
                    };
                    if inflated > budget {
                        return Err(PhotoImportFailure::CompressionRatio);
                    }
                    self.install(tenant, run.created_by, student, photo, read)
                        .await?
                }
            };
            match outcome {
                Ok(()) => progress.counts.updated += 1,
                Err(code) => progress.reject([job_photo_error(photo, code)]),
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

    /// Memeriksa isi entri, menyimpan objeknya, dan memasangnya ke `student`.
    async fn install(
        &self,
        tenant: TenantId,
        actor: UserId,
        student: StudentId,
        photo: &PlannedPhoto,
        read: EntryRead,
    ) -> Result<Result<(), PhotoErrorCode>, PhotoImportFailure> {
        let data = match read {
            EntryRead::Data(data) => data,
            EntryRead::TooLarge => return Ok(Err(PhotoErrorCode::TooLarge)),
            EntryRead::Unreadable => return Ok(Err(PhotoErrorCode::TypeNotAllowed)),
        };
        let Some(format) = MediaFormat::detect_photo(&data) else {
            return Ok(Err(PhotoErrorCode::TypeNotAllowed));
        };
        let id = MediaAssetId::from_uuid(Uuid::now_v7());
        let key = media::storage_key(tenant, MediaCategory::Photos, id, format);
        let size_bytes = match self
            .storage
            .put_stream(&key, format.content_type, Chunks::new(Arc::from(data)))
            .await
        {
            Ok(size) => size,
            Err(PutError::Source(error)) => return Err(StoragePortError::new(error).into()),
            Err(PutError::Storage(error)) => return Err(error.into()),
        };
        let asset = NewMediaAsset {
            id,
            category: MediaCategory::Photos,
            format,
            size_bytes,
            storage_key: key,
            original_name: (!photo.name.is_empty()).then(|| photo.name.clone()),
            created_by: actor,
        };
        match self.students.set_photo(tenant, student, &asset).await {
            Ok(SetPhotoOutcome::Set) => Ok(Ok(())),
            Ok(SetPhotoOutcome::NotFound) => {
                remove_object(&self.storage, &asset.storage_key).await;
                Ok(Err(PhotoErrorCode::NotFound))
            }
            Err(error) => {
                remove_object(&self.storage, &asset.storage_key).await;
                Err(error.into())
            }
        }
    }
}

/// Laporan galat satu entri sebagai entri `job_runs.errors`: `{row, field: nama entri, code}`.
pub fn job_photo_error(photo: &PlannedPhoto, code: PhotoErrorCode) -> JobRowError {
    JobRowError {
        row: photo.row,
        field: photo.name.clone(),
        code: code.code().to_owned(),
        constraint: None,
    }
}

#[cfg(test)]
mod tests {
    use std::net::{IpAddr, Ipv4Addr};
    use std::sync::Mutex;

    use domain::archive::ZipEntryInfo;
    use domain::identity::SessionId;
    use domain::photo_import::PhotoTargets;
    use serde_json::Value;
    use shared::error::{DenyReason, ErrorCode};
    use time::OffsetDateTime;

    use super::*;
    use crate::ports::authz::{Action, EffectivePermissions};
    use crate::ports::job_runs::{JobCounts, Replay, StartOutcome};
    use crate::ports::realtime::Event;
    use crate::ports::storage::{ObjectInfo, StreamError};

    const TENANT: TenantId = TenantId::from_uuid(Uuid::from_u128(1));
    const ADMIN: UserId = UserId::from_uuid(Uuid::from_u128(2));
    const BUDI: StudentId = StudentId::from_uuid(Uuid::from_u128(3));
    const SITI: StudentId = StudentId::from_uuid(Uuid::from_u128(4));
    const JOB: Uuid = Uuid::from_u128(5);
    const KEY: Uuid = Uuid::from_u128(6);
    const MAX_PHOTO: u64 = 64;
    const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR";
    const JPG: &[u8] = b"\xFF\xD8\xFF\xE0\0\x10JFIF\0";

    fn principal() -> Principal {
        Principal {
            tenant: TENANT,
            user: ADMIN,
            session: SessionId::from_uuid(Uuid::from_u128(7)),
            impersonating: false,
            client_ip: IpAddr::V4(Ipv4Addr::new(10, 0, 0, 9)),
        }
    }

    /// Entri ZIP palsu: nama, ukuran terkompresi dan asli yang dinyatakan, isi.
    fn entry(name: &str, data: &[u8]) -> (ZipEntryInfo, EntryContent) {
        let size = data.len() as u64;
        (
            ZipEntryInfo {
                name: name.to_owned(),
                is_dir: name.ends_with('/'),
                compressed_size: size,
                size,
            },
            EntryContent::Data(data.to_vec()),
        )
    }

    #[derive(Clone)]
    enum EntryContent {
        Data(Vec<u8>),
        Unreadable,
    }

    fn zip_bytes(len: usize) -> Vec<u8> {
        let mut bytes = b"PK\x03\x04".to_vec();
        bytes.resize(len.max(4), 0);
        bytes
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
        unreadable_zip: bool,
        entries: Vec<(ZipEntryInfo, EntryContent)>,
        replay: Option<Replay>,
        file: Option<Vec<u8>>,
        begin_none: bool,
        gone: Vec<StudentId>,
        fail_set: bool,
        objects: Mutex<Vec<(String, String, Vec<u8>)>>,
        deleted: Mutex<Vec<String>>,
        started: Mutex<Vec<(IdempotentRequest, NewJobRun)>>,
        records: Mutex<Vec<(JobStatus, JobCounts, Vec<JobRowError>)>>,
        photos: Mutex<Vec<(StudentId, NewMediaAsset)>>,
        reads: Mutex<Vec<(usize, u64)>>,
        events: Mutex<Vec<Event>>,
        opened: Mutex<usize>,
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

    struct FakeArchive<'a> {
        fake: &'a Fake,
        entries: Vec<ZipEntryInfo>,
    }

    impl<'a> ArchiveReader for &'a Fake {
        type Archive = FakeArchive<'a>;

        async fn open(&self, _: Arc<[u8]>) -> Result<FakeArchive<'a>, ArchiveError> {
            *self.opened.lock().unwrap() += 1;
            if self.unreadable_zip {
                return Err(ArchiveError::Unreadable("rusak".into()));
            }
            Ok(FakeArchive {
                fake: self,
                entries: self.entries.iter().map(|(info, _)| info.clone()).collect(),
            })
        }
    }

    impl Archive for FakeArchive<'_> {
        fn entries(&self) -> &[ZipEntryInfo] {
            &self.entries
        }

        async fn read(&self, index: usize, max_bytes: u64) -> Result<EntryRead, ArchiveError> {
            self.fake.reads.lock().unwrap().push((index, max_bytes));
            Ok(match &self.fake.entries[index].1 {
                EntryContent::Data(data) if data.len() as u64 > max_bytes => EntryRead::TooLarge,
                EntryContent::Data(data) => EntryRead::Data(data.clone()),
                EntryContent::Unreadable => EntryRead::Unreadable,
            })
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
            let mut data = Vec::new();
            while let Some(chunk) = body.next_chunk().await.map_err(PutError::Source)? {
                data.extend_from_slice(&chunk);
            }
            let size = data.len() as u64;
            self.objects
                .lock()
                .unwrap()
                .push((key.to_owned(), content_type.to_owned(), data));
            Ok(size)
        }

        async fn get_stream(&self, _: &str) -> Result<Option<Bytes>, StoragePortError> {
            Ok(self.file.clone().map(|file| Bytes(Some(file))))
        }

        async fn get_range(
            &self,
            _: &str,
            _: domain::media::ByteRange,
        ) -> Result<Option<Bytes>, StoragePortError> {
            unreachable!("job import tidak membaca rentang")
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
            _: &Value,
        ) -> Result<StartOutcome, JobRunError> {
            self.started
                .lock()
                .unwrap()
                .push((request.clone(), job.clone()));
            Ok(StartOutcome::Started)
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

    impl StudentPhotos for &Fake {
        async fn photo_targets(&self, _: TenantId) -> Result<PhotoTargets, StudentPortError> {
            Ok(PhotoTargets::new([
                (BUDI, "budi".to_owned(), Some("0012345678".to_owned())),
                (SITI, "siti".to_owned(), None),
            ]))
        }

        async fn set_photo(
            &self,
            _: TenantId,
            student: StudentId,
            photo: &NewMediaAsset,
        ) -> Result<SetPhotoOutcome, StudentPortError> {
            if self.fail_set {
                return Err(StudentPortError::new("database mati"));
            }
            if self.gone.contains(&student) {
                return Ok(SetPhotoOutcome::NotFound);
            }
            self.photos.lock().unwrap().push((student, photo.clone()));
            Ok(SetPhotoOutcome::Set)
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
        let use_case = StartPhotoImport::new(fake, fake, fake, fake);
        let permit = use_case.permit(&who).await?;
        permit.start(KEY, Bytes(Some(body.to_vec()))).await
    }

    async fn run(fake: &Fake) -> Result<(), PhotoImportFailure> {
        RunPhotoImport::new(fake, fake, fake, fake, fake, MAX_PHOTO)
            .run(Some(TENANT), JOB)
            .await
    }

    fn file_code(error: &AppError) -> Option<String> {
        match error {
            AppError::Validation { fields, .. } => {
                fields.first().map(|f| format!("{}:{}", f.field, f.code))
            }
            _ => None,
        }
    }

    fn errors(fake: &Fake) -> Vec<(u32, String, String)> {
        fake.records
            .lock()
            .unwrap()
            .iter()
            .flat_map(|(_, _, errors)| errors.clone())
            .map(|e| (e.row, e.field, e.code))
            .collect()
    }

    #[tokio::test]
    async fn zip_disimpan_lalu_job_dibuat() {
        let fake = Fake {
            entries: vec![
                entry("foto/", b""),
                entry("foto/budi.png", PNG),
                entry("__MACOSX/._budi.png", b"x"),
                entry("siti.jpg", JPG),
            ],
            ..Fake::default()
        };
        let body = zip_bytes(64);
        let id = start(&fake, &body).await.expect("job dibuat");
        let objects = fake.objects.lock().unwrap();
        assert_eq!(
            *objects,
            [(
                storage_key(TENANT, id),
                "application/zip".to_owned(),
                body.clone()
            )]
        );
        let started = fake.started.lock().unwrap();
        let (request, job) = &started[0];
        assert_eq!(request.key, KEY);
        assert_eq!(request.route, ROUTE);
        assert_eq!(request.request_hash, request_hash(ROUTE, &body));
        assert_eq!(job.id, id);
        assert_eq!(job.kind, "import_photos_zip");
        assert_eq!(job.total, 2);
    }

    #[tokio::test]
    async fn ditolak_sebelum_body_tanpa_izin() {
        let fake = Fake {
            deny: true,
            ..Fake::default()
        };
        let error = start(&fake, &zip_bytes(8)).await.expect_err("ditolak");
        assert_eq!(error.code(), ErrorCode::Forbidden);
        assert_eq!(*fake.opened.lock().unwrap(), 0);
    }

    #[tokio::test]
    async fn bukan_zip_atau_zip_rusak_ditolak() {
        let fake = Fake::default();
        let error = start(&fake, b"%PDF-1.7").await.expect_err("bukan zip");
        assert_eq!(file_code(&error).as_deref(), Some("file:type_not_allowed"));
        assert_eq!(*fake.opened.lock().unwrap(), 0);

        let broken = Fake {
            unreadable_zip: true,
            ..Fake::default()
        };
        let error = start(&broken, &zip_bytes(8)).await.expect_err("rusak");
        assert_eq!(file_code(&error).as_deref(), Some("file:type_not_allowed"));
        assert!(broken.objects.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn terlalu_banyak_entri_ditolak() {
        let fake = Fake {
            entries: vec![entry("a.png", PNG); MAX_ZIP_ENTRIES + 1],
            ..Fake::default()
        };
        let error = start(&fake, &zip_bytes(1 << 20)).await.expect_err("banyak");
        assert_eq!(file_code(&error).as_deref(), Some("file:too_large"));
        assert!(fake.started.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn zip_bomb_ditolak_compression_ratio() {
        let (mut bomb, content) = entry("budi.png", PNG);
        bomb.compressed_size = 1_000;
        bomb.size = 1_000 * MAX_COMPRESSION_RATIO + 1;
        let fake = Fake {
            entries: vec![(bomb, content)],
            ..Fake::default()
        };
        let error = start(&fake, &zip_bytes(1 << 20)).await.expect_err("bomb");
        assert_eq!(file_code(&error).as_deref(), Some("file:compression_ratio"));
        assert!(fake.objects.lock().unwrap().is_empty());

        // Rasio total terhadap ukuran arsip, mis. entri bertumpuk.
        let (mut wide, content) = entry("budi.png", PNG);
        wide.compressed_size = 10_000;
        wide.size = 600_000;
        let overlapping = Fake {
            entries: vec![(wide.clone(), content.clone()), (wide, content)],
            ..Fake::default()
        };
        let error = start(&overlapping, &zip_bytes(10_000))
            .await
            .expect_err("total");
        assert_eq!(file_code(&error).as_deref(), Some("file:compression_ratio"));
    }

    #[tokio::test]
    async fn kunci_idempoten_diulang_atau_bentrok() {
        let same = Fake {
            replay: Some(Replay::Same(json!({ "job_id": JOB.to_string() }))),
            ..Fake::default()
        };
        assert_eq!(start(&same, &zip_bytes(8)).await.ok(), Some(JOB));
        assert_eq!(*same.opened.lock().unwrap(), 0);

        let conflict = Fake {
            replay: Some(Replay::Conflict),
            ..Fake::default()
        };
        let error = start(&conflict, &zip_bytes(8)).await.expect_err("bentrok");
        assert_eq!(error.code(), ErrorCode::IdempotencyConflict);
    }

    #[tokio::test]
    async fn foto_dipasang_dan_entri_gagal_dilaporkan() {
        let fake = Fake {
            file: Some(zip_bytes(1 << 20)),
            entries: vec![
                entry("kelas/", b""),
                entry("kelas/BUDI.png", PNG),
                entry("andi.png", PNG),
                entry("0012345678.jpg", JPG),
                entry("siti.gif", b"GIF89a\x01\0\x01\0"),
                entry(".DS_Store", b"x"),
            ],
            ..Fake::default()
        };
        run(&fake).await.expect("selesai");
        // BUDI.png dan 0012345678.jpg menuju siswa yang sama: keduanya ditolak, tidak dibaca.
        assert_eq!(
            errors(&fake),
            [
                (
                    2,
                    "kelas/BUDI.png".to_owned(),
                    "duplicate_in_file".to_owned()
                ),
                (3, "andi.png".to_owned(), "not_found".to_owned()),
                (
                    4,
                    "0012345678.jpg".to_owned(),
                    "duplicate_in_file".to_owned()
                ),
                (5, "siti.gif".to_owned(), "type_not_allowed".to_owned()),
            ]
        );
        assert_eq!(*fake.reads.lock().unwrap(), [(4, MAX_PHOTO)]);
        assert!(fake.photos.lock().unwrap().is_empty());
        let records = fake.records.lock().unwrap();
        let (status, counts, _) = records.last().unwrap();
        assert_eq!(*status, JobStatus::Succeeded);
        assert_eq!((counts.processed, counts.updated, counts.failed), (4, 0, 4));
        assert_eq!(*fake.deleted.lock().unwrap(), [storage_key(TENANT, JOB)]);
    }

    #[tokio::test]
    async fn foto_sah_disimpan_dengan_nama_acak() {
        let fake = Fake {
            file: Some(zip_bytes(1 << 20)),
            entries: vec![entry("foto/Budi.png", PNG), entry("siti.jpg", JPG)],
            ..Fake::default()
        };
        run(&fake).await.expect("selesai");
        let photos = fake.photos.lock().unwrap();
        assert_eq!(photos.len(), 2);
        let (student, asset) = &photos[0];
        assert_eq!(*student, BUDI);
        assert_eq!(asset.category, MediaCategory::Photos);
        assert_eq!(asset.format.ext, "png");
        assert_eq!(asset.size_bytes, PNG.len() as u64);
        assert_eq!(asset.original_name.as_deref(), Some("foto/Budi.png"));
        assert_eq!(asset.created_by, ADMIN);
        assert_eq!(
            asset.storage_key,
            format!("tenants/{TENANT}/photos/{}.png", asset.id)
        );
        assert_eq!(photos[1].0, SITI);
        let objects = fake.objects.lock().unwrap();
        assert_eq!(objects[0].0, asset.storage_key);
        assert_eq!(objects[0].1, "image/png");
        assert_eq!(objects[0].2, PNG);
        let records = fake.records.lock().unwrap();
        let (_, counts, _) = records.last().unwrap();
        assert_eq!((counts.processed, counts.updated, counts.failed), (2, 2, 0));
        assert!(matches!(
            fake.events.lock().unwrap().last(),
            Some(Event::JobProgress {
                status: "succeeded",
                processed: 2,
                total: 2,
                kind: "import_photos_zip",
                ..
            })
        ));
    }

    #[tokio::test]
    async fn foto_terlalu_besar_rusak_atau_siswa_terhapus() {
        let big = vec![0xFF; MAX_PHOTO as usize + 1];
        let mut fake = Fake {
            file: Some(zip_bytes(1 << 20)),
            entries: vec![entry("budi.png", &big), entry("siti.jpg", JPG)],
            gone: vec![SITI],
            ..Fake::default()
        };
        run(&fake).await.expect("selesai");
        assert_eq!(
            errors(&fake),
            [
                (1, "budi.png".to_owned(), "too_large".to_owned()),
                (2, "siti.jpg".to_owned(), "not_found".to_owned()),
            ]
        );
        // Objek foto siswa yang terhapus dihapus lagi.
        let objects = fake.objects.lock().unwrap().clone();
        assert_eq!(objects.len(), 1);
        assert!(fake.deleted.lock().unwrap().contains(&objects[0].0));

        fake = Fake {
            file: Some(zip_bytes(1 << 20)),
            entries: vec![(entry("budi.png", b"").0, EntryContent::Unreadable)],
            ..Fake::default()
        };
        run(&fake).await.expect("selesai");
        assert_eq!(
            errors(&fake),
            [(1, "budi.png".to_owned(), "type_not_allowed".to_owned())]
        );
    }

    #[tokio::test]
    async fn byte_terdekompresi_melewati_rasio_menghentikan_job() {
        // Ukuran di direktori pusat kecil, tetapi isinya besar.
        let (mut lying, _) = entry("budi.png", PNG);
        lying.size = 1;
        let mut content = PNG.to_vec();
        content.resize(500, 0);
        let fake = Fake {
            file: Some(zip_bytes(4)),
            entries: vec![(lying, EntryContent::Data(content))],
            ..Fake::default()
        };
        let error = RunPhotoImport::new(&fake, &fake, &fake, &fake, &fake, 1 << 20)
            .run(Some(TENANT), JOB)
            .await
            .expect_err("dihentikan");
        assert!(matches!(error, PhotoImportFailure::CompressionRatio));
        assert!(fake.photos.lock().unwrap().is_empty());
        let records = fake.records.lock().unwrap();
        assert_eq!(records.last().unwrap().0, JobStatus::Failed);
        assert_eq!(*fake.deleted.lock().unwrap(), [storage_key(TENANT, JOB)]);
    }

    #[tokio::test]
    async fn galat_database_menggagalkan_job_dan_objek_dihapus() {
        let fake = Fake {
            file: Some(zip_bytes(1 << 20)),
            entries: vec![entry("budi.png", PNG)],
            fail_set: true,
            ..Fake::default()
        };
        let error = run(&fake).await.expect_err("gagal");
        assert!(matches!(error, PhotoImportFailure::Students(_)));
        let photo_key = fake.objects.lock().unwrap()[0].0.clone();
        let deleted = fake.deleted.lock().unwrap();
        assert!(deleted.contains(&photo_key));
        assert!(deleted.contains(&storage_key(TENANT, JOB)));
    }

    #[tokio::test]
    async fn job_dilewati_berkas_hilang_dan_ditinggalkan() {
        let skipped = Fake {
            begin_none: true,
            ..Fake::default()
        };
        run(&skipped).await.expect("dilewati");
        assert!(skipped.records.lock().unwrap().is_empty());
        assert_eq!(*skipped.deleted.lock().unwrap(), [storage_key(TENANT, JOB)]);

        let missing = Fake::default();
        let error = run(&missing).await.expect_err("hilang");
        assert!(matches!(error, PhotoImportFailure::MissingFile));

        let abandoned = Fake::default();
        RunPhotoImport::new(
            &abandoned, &abandoned, &abandoned, &abandoned, &abandoned, 1,
        )
        .abandon(Some(TENANT), JOB)
        .await
        .expect("ditandai");
        assert!(matches!(
            abandoned.events.lock().unwrap().as_slice(),
            [Event::JobProgress {
                status: "failed",
                kind: "import_photos_zip",
                ..
            }]
        ));
        assert_eq!(
            *abandoned.deleted.lock().unwrap(),
            [storage_key(TENANT, JOB)]
        );

        let error = RunPhotoImport::new(&missing, &missing, &missing, &missing, &missing, 1)
            .run(None, JOB)
            .await
            .expect_err("tanpa tenant");
        assert!(matches!(error, PhotoImportFailure::NoTenant));
    }

    #[test]
    fn laporan_entri() {
        let photo = PlannedPhoto {
            index: 2,
            row: 3,
            name: "budi.png".to_owned(),
            target: Err(PhotoErrorCode::NotFound),
        };
        let error = job_photo_error(&photo, PhotoErrorCode::TooLarge);
        assert_eq!(
            (
                error.row,
                error.field.as_str(),
                error.code.as_str(),
                error.constraint
            ),
            (3, "budi.png", "too_large", None)
        );
    }
}
