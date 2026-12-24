//! Import soal massal (PRD QB-08, QB-09, 6.4; BE §12; Q-136 opsi a).
//!
//! [`StartQuestionImport`] (API, `POST /admin/question-packages/{id}/questions/bulk`):
//!
//! 1. `questions:create` pada tenant, lalu `questions:update` pada paket (ABAC-02), seperti membuat
//!    satu soal; paket yang tidak terlihat `not_found`.
//! 2. Kunci idempoten diperiksa: kunci dan body yang sama mengembalikan job yang sama.
//! 3. `format`, `duplicate_mode`, dan jumlah soal (1–[`MAX_IMPORT_QUESTIONS`]) diperiksa, lalu
//!    setiap soal divalidasi seperti membuat satu soal: galat field `questions[i].…` (i mulai 0),
//!    lalu `missing_answer_key`, lalu `duplicate_options`, keduanya dengan `details.numbers`.
//! 4. Paket yang sudah dikerjakan peserta ditolak `package_locked` (QB-12).
//! 5. Mode kosong dan ada duplikat: 409 `duplicates` dengan `details.duplicates`.
//! 6. Body disimpan di object storage, lalu `job_runs` + `jobs` dibuat bersama kunci idempoten.
//!
//! [`RunQuestionImport`] (worker, job `import_questions`, `max_attempts = 1`): memvalidasi ulang,
//! lalu [`QuestionStore::import`] menyimpan dalam satu transaksi dengan paket dikunci dan duplikat
//! dicek ulang terhadap isi paket saat itu, sehingga dua import bersamaan berkas yang sama dengan
//! mode kosong atau `skip` menghasilkan tepat satu salinan (PRD 6.4). Hasil di `job_runs`:
//! `created` soal tersimpan, `failed` duplikat yang dilewati atau penyebab gagal, dan `errors`
//! `{row: nomor soal, field, code, constraint}`; galat yang mengenai seluruh import memakai
//! `row = 0`. Body dihapus setelah job berakhir.

use std::collections::BTreeMap;
use std::net::IpAddr;
use std::sync::Arc;

use domain::audit::AuditAction;
use domain::authz::catalog::perm;
use domain::question_bank::{QuestionId, QuestionPackageId};
use domain::question_import::{
    Duplicate, DuplicateKeys, DuplicateMode, DuplicateOf, ExistingQuestion, ImportFormat,
    JSON_CONTENT_TYPE, MAX_IMPORT_BODY_BYTES, MAX_IMPORT_QUESTIONS, find_duplicates, storage_key,
};
use domain::tenant::TenantId;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use shared::error::{AppError, ConflictCode};
use uuid::Uuid;

use super::package_locked;
use super::packages::ManagePackages;
use super::questions::{BatchIssues, QuestionInput, audit_entry, check_batch};
use crate::master::Fields;
use crate::ports::authz::{Authorizer, Principal, Resource};
use crate::ports::job_runs::{
    IdempotentRequest, JobRowError, JobRun, JobRunError, JobStatus, NewJobRun, TenantJobs,
};
use crate::ports::question_packages::QuestionPackageStore;
use crate::ports::questions::{
    ImportItem, ImportSaved, NewQuestion, QuestionPortError, QuestionStore,
};
use crate::ports::realtime::EventPublisher;
use crate::ports::storage::{ObjectStorage, StoragePortError};
use crate::upload_job::{
    Chunks, DownloadError, Progress, download, launch, remove_object, replayed, request_hash,
};

/// Jenis job (BE §12).
pub const JOB_KIND: &str = "import_questions";
/// Rute yang ikut di-hash bersama body (`request_hash`, ADR-0011).
pub const ROUTE: &str = "POST /api/v1/admin/question-packages/{id}/questions/bulk";

/// Body import sebelum diperiksa; field yang tidak dikirim berupa string kosong atau daftar kosong.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct QuestionImportInput {
    pub format: String,
    pub duplicate_mode: String,
    pub questions: Vec<QuestionInput>,
}

/// Isi objek import di storage: body request beserta paket tujuannya. Juga yang di-hash untuk
/// kunci idempoten, sehingga kunci yang sama untuk paket lain ditolak `idempotency_conflict`.
#[derive(Debug, Serialize, Deserialize)]
struct ImportDocument {
    package_id: String,
    format: String,
    duplicate_mode: String,
    questions: Vec<QuestionInput>,
}

/// `details.duplicates[]` galat 409 `duplicates` (Q-136).
fn duplicate_details(duplicates: &[Duplicate]) -> Value {
    let list: Vec<Value> = duplicates
        .iter()
        .map(|duplicate| {
            let (existing_id, existing_number, file_number) = match duplicate.of {
                DuplicateOf::Existing { id, number } => (Some(id.to_string()), Some(number), None),
                DuplicateOf::File { number } => (None, None, Some(number)),
            };
            json!({
                "number": duplicate.number,
                "match": duplicate.matched.as_str(),
                "existing_question_id": existing_id,
                "existing_number": existing_number,
                "file_number": file_number,
            })
        })
        .collect();
    json!({ "duplicates": list })
}

/// Memulai import soal.
pub struct StartQuestionImport<S, P, Q, J, A> {
    storage: S,
    packages: ManagePackages<P, A>,
    store: Q,
    jobs: J,
}

impl<S, P, Q, J, A> StartQuestionImport<S, P, Q, J, A>
where
    S: ObjectStorage,
    P: QuestionPackageStore,
    Q: QuestionStore,
    J: TenantJobs,
    A: Authorizer,
{
    pub fn new(storage: S, packages: ManagePackages<P, A>, store: Q, jobs: J) -> Self {
        Self {
            storage,
            packages,
            store,
            jobs,
        }
    }

    /// Langkah pertama: `questions:create` pada tenant, lalu `questions:update` pada paket
    /// (ABAC-02), sebelum kunci idempoten dan body diperiksa.
    pub async fn permit<'a>(
        &'a self,
        who: &'a Principal,
        package: QuestionPackageId,
    ) -> Result<QuestionImportPermit<'a, S, P, Q, J, A>, AppError> {
        self.packages
            .authorizer
            .authorize(who, perm::QUESTIONS_CREATE, &Resource::tenant(who.tenant))
            .await?;
        let (found, _) = self
            .packages
            .permitted(who, package, perm::QUESTIONS_UPDATE)
            .await?;
        Ok(QuestionImportPermit {
            start: self,
            who,
            package,
            locked: found.locked,
        })
    }
}

/// Import yang sudah diotorisasi untuk satu pengguna dan satu paket.
pub struct QuestionImportPermit<'a, S, P, Q, J, A> {
    start: &'a StartQuestionImport<S, P, Q, J, A>,
    who: &'a Principal,
    package: QuestionPackageId,
    /// Paket sudah dikerjakan peserta saat diotorisasi; job memeriksa ulang di dalam transaksi.
    locked: bool,
}

impl<S, P, Q, J, A> QuestionImportPermit<'_, S, P, Q, J, A>
where
    S: ObjectStorage,
    P: QuestionPackageStore,
    Q: QuestionStore,
    J: TenantJobs,
    A: Authorizer,
{
    /// Membuat job import dengan kunci idempoten `key`; mengembalikan `job_id`. Kunci dan body
    /// yang sama mengembalikan `job_id` yang sama.
    pub async fn start(self, key: Uuid, input: QuestionImportInput) -> Result<Uuid, AppError> {
        let Self {
            start,
            who,
            package,
            locked,
        } = self;
        let document = ImportDocument {
            package_id: package.to_string(),
            format: input.format,
            duplicate_mode: input.duplicate_mode,
            questions: input.questions,
        };
        let bytes = serde_json::to_vec(&document).map_err(AppError::internal)?;
        let request = IdempotentRequest {
            key,
            user: who.user,
            route: ROUTE,
            request_hash: request_hash(ROUTE, &bytes),
        };
        if let Some(id) = replayed(start.jobs.replay(who.tenant, &request).await?)? {
            return Ok(id);
        }

        let mut fields = Fields::default();
        let format = match document.format.trim() {
            "" => {
                fields.push("format", "required");
                None
            }
            text => {
                let format = ImportFormat::parse(text).ok();
                if format.is_none() {
                    fields.push("format", "invalid");
                }
                format
            }
        };
        let mode = DuplicateMode::parse(document.duplicate_mode.trim()).ok();
        if mode.is_none() {
            fields.push("duplicate_mode", "invalid");
        }
        match document.questions.len() {
            0 => fields.push("questions", "required"),
            count if count > MAX_IMPORT_QUESTIONS => fields.push("questions", "too_large"),
            _ => {}
        }
        fields.finish()?;
        let (Some(format), Some(mode)) = (format, mode) else {
            return Err(AppError::internal("format atau mode import tidak terbaca"));
        };
        let total = u32::try_from(document.questions.len()).map_err(AppError::internal)?;

        let ready = check_batch(&start.store, who.tenant, package, document.questions)
            .await?
            .map_err(BatchIssues::into_error)?;
        if locked {
            return Err(package_locked());
        }
        if mode == DuplicateMode::Reject {
            let existing: Vec<ExistingQuestion> = start
                .store
                .all(who.tenant, package)
                .await?
                .iter()
                .map(|question| question.as_existing())
                .collect();
            let incoming: Vec<DuplicateKeys> = ready
                .iter()
                .map(|(kind, body)| body.duplicate_keys(*kind))
                .collect();
            let duplicates = find_duplicates(&existing, &incoming);
            if !duplicates.is_empty() {
                return Err(AppError::Conflict {
                    code: ConflictCode::Duplicates,
                    details: duplicate_details(&duplicates),
                });
            }
        }

        let id = Uuid::now_v7();
        let job = NewJobRun {
            id,
            kind: JOB_KIND,
            created_by: who.user,
            total,
            payload: json!({
                "ip": who.client_ip.to_string(),
                "format": format.as_str(),
            }),
        };
        launch(
            &start.storage,
            &start.jobs,
            who.tenant,
            &request,
            &job,
            &storage_key(who.tenant, id),
            JSON_CONTENT_TYPE,
            Chunks::new(Arc::from(bytes)),
        )
        .await
    }
}

/// Galat yang menghentikan job; pesannya disimpan di `jobs.last_error`, tanpa isi soal.
#[derive(Debug, thiserror::Error)]
pub enum QuestionImportFailure {
    #[error("job import soal tanpa tenant")]
    NoTenant,
    #[error("payload atau berkas job import soal tidak sah")]
    BadPayload,
    #[error("berkas import soal tidak ada di object storage")]
    MissingFile,
    #[error("berkas import soal di object storage melebihi batas ukuran")]
    FileTooLarge,
    #[error(transparent)]
    Storage(#[from] StoragePortError),
    #[error(transparent)]
    Questions(#[from] QuestionPortError),
    #[error(transparent)]
    Jobs(#[from] JobRunError),
}

impl From<DownloadError> for QuestionImportFailure {
    fn from(error: DownloadError) -> Self {
        match error {
            DownloadError::Missing => Self::MissingFile,
            DownloadError::TooLarge => Self::FileTooLarge,
            DownloadError::Storage(error) => Self::Storage(error),
        }
    }
}

/// Galat `job_runs.errors` satu baris.
fn row_error(row: u32, field: &str, code: &str, constraint: Option<&str>) -> JobRowError {
    JobRowError {
        row,
        field: field.to_owned(),
        code: code.to_owned(),
        constraint: constraint.map(str::to_owned),
    }
}

/// Duplikat sebagai galat `duplicates` pada soal bernomor `number`, `constraint` = jenisnya.
fn duplicate_error(duplicate: &Duplicate) -> JobRowError {
    row_error(
        duplicate.number,
        "questions",
        "duplicates",
        Some(duplicate.matched.as_str()),
    )
}

/// Galat validasi ulang per soal; satu soal dihitung sekali di `failed`.
fn reject_issues(progress: &mut Progress, issues: BatchIssues) {
    let mut rows: BTreeMap<u32, Vec<JobRowError>> = BTreeMap::new();
    for (number, error) in issues.fields {
        rows.entry(number)
            .or_default()
            .push(row_error(number, &error.field, &error.code, None));
    }
    for number in issues.missing_key {
        rows.entry(number).or_default().push(row_error(
            number,
            "questions",
            "missing_answer_key",
            None,
        ));
    }
    for number in issues.duplicates {
        rows.entry(number).or_default().push(row_error(
            number,
            "questions",
            "duplicate_options",
            None,
        ));
    }
    for errors in rows.into_values() {
        progress.reject(errors);
    }
}

/// Menjalankan job `import_questions`.
pub struct RunQuestionImport<S, Q, J, P> {
    storage: S,
    store: Q,
    jobs: J,
    publisher: P,
}

impl<S, Q, J, P> RunQuestionImport<S, Q, J, P>
where
    S: ObjectStorage,
    Q: QuestionStore,
    J: TenantJobs,
    P: EventPublisher,
{
    pub fn new(storage: S, store: Q, jobs: J, publisher: P) -> Self {
        Self {
            storage,
            store,
            jobs,
            publisher,
        }
    }

    /// Menjalankan job `id` milik `tenant`. Job yang sudah tidak `queued` dilewati.
    pub async fn run(
        &self,
        tenant: Option<TenantId>,
        id: Uuid,
        payload: &Value,
    ) -> Result<(), QuestionImportFailure> {
        let tenant = tenant.ok_or(QuestionImportFailure::NoTenant)?;
        let object = storage_key(tenant, id);
        let Some(run) = self.jobs.begin(tenant, id).await? else {
            tracing::warn!(job_id = %id, "job import soal tidak lagi menunggu; dilewati");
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
            Ok(status) => status,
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
    ) -> Result<(), QuestionImportFailure> {
        let tenant = tenant.ok_or(QuestionImportFailure::NoTenant)?;
        if let Some(run) = self.jobs.abandon(tenant, id).await? {
            Progress::new(JOB_KIND, &run)
                .publish(&self.publisher, tenant, JobStatus::Failed)
                .await;
        }
        remove_object(&self.storage, &storage_key(tenant, id)).await;
        Ok(())
    }

    /// Validasi ulang dan penyimpanan; mengembalikan status akhir job.
    async fn process(
        &self,
        tenant: TenantId,
        object: &str,
        run: &JobRun,
        payload: &Value,
        progress: &mut Progress,
    ) -> Result<JobStatus, QuestionImportFailure> {
        let ip: IpAddr = payload
            .get("ip")
            .and_then(Value::as_str)
            .and_then(|ip| ip.parse().ok())
            .ok_or(QuestionImportFailure::BadPayload)?;
        let bytes = download(&self.storage, object, MAX_IMPORT_BODY_BYTES as u64).await?;
        let document: ImportDocument =
            serde_json::from_slice(&bytes).map_err(|_| QuestionImportFailure::BadPayload)?;
        let mode = DuplicateMode::parse(document.duplicate_mode.trim())
            .map_err(|_| QuestionImportFailure::BadPayload)?;
        let package = Uuid::parse_str(&document.package_id)
            .map(QuestionPackageId::from_uuid)
            .map_err(|_| QuestionImportFailure::BadPayload)?;
        progress.total = u32::try_from(document.questions.len()).unwrap_or(u32::MAX);

        let ready = check_batch(&self.store, tenant, package, document.questions).await?;
        progress.counts.processed = progress.total;
        let ready = match ready {
            Ok(ready) => ready,
            Err(issues) => {
                reject_issues(progress, issues);
                return Ok(JobStatus::Failed);
            }
        };
        let items: Vec<ImportItem> = ready
            .into_iter()
            .map(|(kind, body)| {
                let id = QuestionId::from_uuid(Uuid::now_v7());
                let mut audit =
                    audit_entry(run.created_by, ip, AuditAction::QuestionCreate, package, id);
                audit
                    .details
                    .insert("import_job_id".to_owned(), json!(run.id.to_string()));
                ImportItem {
                    question: NewQuestion {
                        id,
                        package_id: package,
                        kind,
                        body,
                        created_by: run.created_by,
                    },
                    audit,
                }
            })
            .collect();

        Ok(
            match self.store.import(tenant, package, &items, mode).await? {
                ImportSaved::Saved { created, skipped } => {
                    progress.counts.created = created;
                    for duplicate in &skipped {
                        progress.reject([duplicate_error(duplicate)]);
                    }
                    JobStatus::Succeeded
                }
                ImportSaved::Rejected(duplicates) => {
                    for duplicate in &duplicates {
                        progress.reject([duplicate_error(duplicate)]);
                    }
                    JobStatus::Failed
                }
                ImportSaved::NotFound => {
                    progress.reject([row_error(0, "package_id", "not_found", None)]);
                    JobStatus::Failed
                }
                ImportSaved::Locked => {
                    progress.reject([row_error(0, "package_id", "package_locked", None)]);
                    JobStatus::Failed
                }
                ImportSaved::PassageUnavailable { number } => {
                    progress.reject([row_error(number, "passage_id", "invalid", None)]);
                    JobStatus::Failed
                }
            },
        )
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use domain::question_bank::QuestionType;
    use domain::question_import::DuplicateMatch;
    use shared::error::ErrorCode;
    use time::OffsetDateTime;

    use super::*;
    use crate::ports::job_runs::{JobCounts, Replay, StartOutcome};
    use crate::ports::realtime::Event;
    use crate::ports::storage::{ByteSource, ObjectInfo, PutError, StreamError};
    use crate::question_bank::packages::tests::{
        Fake, GURU, OTHER, PACKAGE, TENANT, fields, guru, package, pairs, principal,
    };
    use crate::question_bank::questions::tests::{Store, question};
    use crate::question_bank::questions::{OptionInput, QuestionInput};

    const KEY: Uuid = Uuid::from_u128(70);
    const JOB: Uuid = Uuid::from_u128(71);
    const MEDIA: &str = "0193a000-0000-7000-8000-0000000000a1";

    struct Bytes(Option<Vec<u8>>);

    impl ByteSource for Bytes {
        async fn next_chunk(&mut self) -> Result<Option<Vec<u8>>, StreamError> {
            Ok(self.0.take())
        }
    }

    #[derive(Default)]
    struct Infra {
        replay: Option<Replay>,
        objects: Mutex<Vec<(String, String, Vec<u8>)>>,
        /// Isi objek yang dibaca job.
        file: Option<Vec<u8>>,
        deleted: Mutex<Vec<String>>,
        started: Mutex<Vec<(IdempotentRequest, NewJobRun)>>,
        records: Mutex<Vec<(JobStatus, JobCounts, Vec<JobRowError>)>>,
        events: Mutex<Vec<Event>>,
    }

    impl ObjectStorage for &Infra {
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
            unreachable!("import soal tidak membaca rentang")
        }

        async fn delete(&self, key: &str) -> Result<(), StoragePortError> {
            self.deleted.lock().unwrap().push(key.to_owned());
            Ok(())
        }

        async fn head(&self, _: &str) -> Result<Option<ObjectInfo>, StoragePortError> {
            Ok(None)
        }
    }

    fn run_row() -> JobRun {
        JobRun {
            id: JOB,
            kind: JOB_KIND.to_owned(),
            created_by: GURU,
            status: JobStatus::Running,
            total: 2,
            counts: JobCounts::default(),
            errors: Vec::new(),
            created_at: OffsetDateTime::UNIX_EPOCH,
            updated_at: OffsetDateTime::UNIX_EPOCH,
        }
    }

    impl TenantJobs for &Infra {
        async fn replay(&self, _: TenantId, _: &IdempotentRequest) -> Result<Replay, JobRunError> {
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
            Ok(Some(run_row()))
        }

        async fn record(
            &self,
            _: TenantId,
            _: Uuid,
            status: JobStatus,
            counts: JobCounts,
            errors: &[JobRowError],
        ) -> Result<(), JobRunError> {
            self.records
                .lock()
                .unwrap()
                .push((status, counts, errors.to_vec()));
            Ok(())
        }

        async fn abandon(&self, _: TenantId, _: Uuid) -> Result<Option<JobRun>, JobRunError> {
            Ok(Some(run_row()))
        }

        async fn get(&self, _: TenantId, _: Uuid) -> Result<Option<JobRun>, JobRunError> {
            Err(JobRunError::new("tidak dipakai"))
        }
    }

    impl EventPublisher for &Infra {
        async fn publish(&self, _: TenantId, event: &Event) {
            self.events.lock().unwrap().push(event.clone());
        }
    }

    fn details(err: &AppError) -> Value {
        match err {
            AppError::Validation { details, .. } | AppError::Conflict { details, .. } => {
                details.clone()
            }
            other => panic!("tanpa details: {other:?}"),
        }
    }

    fn choice(content: &str, correct: bool) -> QuestionInput {
        QuestionInput {
            kind: Some("multiple_choice".to_owned()),
            content: content.to_owned(),
            options: vec![
                OptionInput {
                    id: None,
                    content: "Jakarta".to_owned(),
                    is_correct: correct,
                },
                OptionInput {
                    id: None,
                    content: "Bandung".to_owned(),
                    is_correct: false,
                },
            ],
            ..QuestionInput::default()
        }
    }

    fn input(mode: &str, questions: Vec<QuestionInput>) -> QuestionImportInput {
        QuestionImportInput {
            format: "docx".to_owned(),
            duplicate_mode: mode.to_owned(),
            questions,
        }
    }

    async fn start(
        fake: &Fake,
        store: &Store,
        infra: &Infra,
        input: QuestionImportInput,
    ) -> Result<Uuid, AppError> {
        let who = principal(GURU);
        let use_case =
            StartQuestionImport::new(infra, ManagePackages::new(fake, fake), store, infra);
        use_case
            .permit(&who, PACKAGE)
            .await?
            .start(KEY, input)
            .await
    }

    #[tokio::test]
    async fn body_disimpan_lalu_job_dibuat() {
        let fake = guru(Some(package(GURU, Vec::new())));
        let (store, infra) = (Store::default(), Infra::default());
        let questions = vec![choice("Soal 1", true), choice("Soal 2", true)];
        let id = start(&fake, &store, &infra, input("", questions.clone()))
            .await
            .unwrap();

        let authorized: Vec<&str> = fake
            .authorized
            .lock()
            .unwrap()
            .iter()
            .map(|(action, _)| *action)
            .collect();
        assert_eq!(authorized, ["questions:create", "questions:update"]);
        let started = infra.started.lock().unwrap();
        let (request, job) = &started[0];
        assert_eq!(job.id, id);
        assert_eq!(job.kind, JOB_KIND);
        assert_eq!(job.total, 2);
        assert_eq!(job.payload["format"], "docx");
        assert_eq!(request.route, ROUTE);
        let objects = infra.objects.lock().unwrap();
        let (key, content_type, data) = &objects[0];
        assert_eq!(key, &storage_key(TENANT, id));
        assert_eq!(content_type, JSON_CONTENT_TYPE);
        let stored: ImportDocument = serde_json::from_slice(data).unwrap();
        assert_eq!(stored.package_id, PACKAGE.to_string());
        assert_eq!(stored.questions, questions);
        assert!(store.imports.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn bentuk_body_dan_soal_diperiksa_berurutan() {
        let fake = guru(Some(package(GURU, Vec::new())));
        let (store, infra) = (Store::default(), Infra::default());
        let mut bad = input("semua", Vec::new());
        bad.format = String::new();
        let err = start(&fake, &store, &infra, bad).await.unwrap_err();
        assert_eq!(
            fields(&err),
            pairs(&[
                ("format", "required"),
                ("duplicate_mode", "invalid"),
                ("questions", "required"),
            ])
        );
        let mut bad = input("", vec![choice("x", true); MAX_IMPORT_QUESTIONS + 1]);
        bad.format = "pdf".to_owned();
        let err = start(&fake, &store, &infra, bad).await.unwrap_err();
        assert_eq!(
            fields(&err),
            pairs(&[("format", "invalid"), ("questions", "too_large")])
        );

        // Galat field soal didahulukan, dengan awalan `questions[i].`.
        let mut empty = choice(" ", true);
        empty.options[1].content = "Jakarta".to_owned();
        let mut media = choice(&format!("![](media:{MEDIA})"), true);
        media.passage_id = Some(Uuid::from_u128(5).to_string());
        let store = Store {
            missing: vec![domain::media::MediaAssetId::from_uuid(
                Uuid::parse_str(MEDIA).unwrap(),
            )],
            ..Store::default()
        };
        let questions = vec![choice("Soal 1", false), empty, media];
        let err = start(&fake, &store, &infra, input("", questions))
            .await
            .unwrap_err();
        assert_eq!(
            fields(&err),
            pairs(&[
                ("questions[1].content", "required"),
                ("questions[2].content", "invalid"),
                ("questions[2].passage_id", "invalid"),
            ])
        );

        // Tanpa galat field: tanpa kunci lalu opsi kembar, dengan nomor soal di berkas.
        let mut twin = choice("Soal 3", true);
        twin.options[1].content = "jakarta".to_owned();
        let store = Store::default();
        let questions = vec![
            choice("Soal 1", false),
            choice("Soal 2", true),
            twin.clone(),
        ];
        let err = start(&fake, &store, &infra, input("", questions))
            .await
            .unwrap_err();
        assert_eq!(err.code(), ErrorCode::MissingAnswerKey);
        assert_eq!(details(&err), json!({ "numbers": [1] }));
        let err = start(&fake, &store, &infra, input("", vec![twin.clone(), twin]))
            .await
            .unwrap_err();
        assert_eq!(err.code(), ErrorCode::DuplicateOptions);
        assert_eq!(details(&err), json!({ "numbers": [1, 2] }));
        assert!(infra.started.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn izin_dan_paket_terkunci() {
        let (store, infra) = (Store::default(), Infra::default());
        // Tanpa `questions:create`.
        let mut fake = guru(Some(package(GURU, Vec::new())));
        fake.allow = vec!["questions:view", "questions:update"];
        let err = start(&fake, &store, &infra, input("", vec![choice("Soal", true)]))
            .await
            .unwrap_err();
        assert_eq!(err.code(), ErrorCode::Forbidden);
        // Paket guru lain yang tidak dibagikan, atau yang tidak ada, tidak terlihat.
        for stored in [Some(package(OTHER, Vec::new())), None] {
            let fake = guru(stored);
            let err = start(&fake, &store, &infra, input("", vec![choice("Soal", true)]))
                .await
                .unwrap_err();
            assert_eq!(err.code(), ErrorCode::NotFound);
        }

        let mut locked = package(GURU, Vec::new());
        locked.locked = true;
        let fake = guru(Some(locked));
        // Validasi didahulukan.
        let err = start(&fake, &store, &infra, input("", vec![choice(" ", true)]))
            .await
            .unwrap_err();
        assert_eq!(err.code(), ErrorCode::ValidationFailed);
        let err = start(&fake, &store, &infra, input("", vec![choice("Soal", true)]))
            .await
            .unwrap_err();
        assert_eq!(err.code(), ErrorCode::PackageLocked);
        assert!(infra.started.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn duplikat_ditolak_bila_mode_kosong() {
        let fake = guru(Some(package(GURU, Vec::new())));
        let infra = Infra::default();
        let existing = choice("Ibu kota Indonesia?", true);
        let mut existing_question = question(
            QuestionType::MultipleChoice,
            crate::ports::questions::QuestionBody {
                passage_id: None,
                content: existing.content.clone(),
                explanation: None,
                weight: domain::question_bank::QuestionWeight::DEFAULT,
                options: Vec::new(),
                statements: Vec::new(),
                pairs: Vec::new(),
            },
        );
        existing_question.number = 4;
        let store = Store {
            all: vec![existing_question.clone()],
            ..Store::default()
        };
        let questions = vec![
            choice("Soal baru", true),
            choice("**Ibu kota** Indonesia", true),
            choice("Soal baru", true),
        ];
        let err = start(&fake, &store, &infra, input("", questions.clone()))
            .await
            .unwrap_err();
        assert_eq!(err.code(), ErrorCode::Duplicates);
        assert_eq!(
            details(&err),
            json!({ "duplicates": [
                {
                    "number": 2,
                    "match": "similar",
                    "existing_question_id": existing_question.id.to_string(),
                    "existing_number": 4,
                    "file_number": null,
                },
                {
                    "number": 3,
                    "match": "exact",
                    "existing_question_id": null,
                    "existing_number": null,
                    "file_number": 1,
                },
            ] })
        );
        assert!(infra.started.lock().unwrap().is_empty());

        // `skip` dan `all` diteruskan ke job; duplikat dicek ulang di sana.
        for mode in ["skip", "all"] {
            start(&fake, &store, &infra, input(mode, questions.clone()))
                .await
                .unwrap();
        }
        assert_eq!(infra.started.lock().unwrap().len(), 2);
    }

    #[tokio::test]
    async fn kunci_idempoten_mengulang_job_pertama() {
        let fake = guru(Some(package(GURU, Vec::new())));
        let store = Store::default();
        let infra = Infra {
            replay: Some(Replay::Same(json!({ "job_id": JOB.to_string() }))),
            ..Infra::default()
        };
        // Body yang belum divalidasi pun mengulang jawaban pertama.
        let id = start(&fake, &store, &infra, input("", Vec::new()))
            .await
            .unwrap();
        assert_eq!(id, JOB);
        assert!(infra.objects.lock().unwrap().is_empty());
        let infra = Infra {
            replay: Some(Replay::Conflict),
            ..Infra::default()
        };
        let err = start(&fake, &store, &infra, input("", vec![choice("Soal", true)]))
            .await
            .unwrap_err();
        assert_eq!(err.code(), ErrorCode::IdempotencyConflict);
    }

    /// Body yang disimpan request untuk `questions` dengan `mode`.
    async fn stored_body(mode: &str, questions: Vec<QuestionInput>) -> Vec<u8> {
        let fake = guru(Some(package(GURU, Vec::new())));
        let (store, infra) = (Store::default(), Infra::default());
        start(&fake, &store, &infra, input(mode, questions))
            .await
            .unwrap();
        let objects = infra.objects.lock().unwrap();
        objects[0].2.clone()
    }

    async fn run(store: &Store, infra: &Infra) -> Result<(), QuestionImportFailure> {
        RunQuestionImport::new(infra, store, infra, infra)
            .run(
                Some(TENANT),
                JOB,
                &json!({ "ip": "10.0.0.7", "format": "docx" }),
            )
            .await
    }

    /// `(row, field, code, constraint)`.
    type Row = (u32, String, String, Option<String>);

    fn last(infra: &Infra) -> (JobStatus, JobCounts, Vec<Row>) {
        let records = infra.records.lock().unwrap();
        let (status, counts, _) = records.last().cloned().unwrap();
        let errors = records
            .iter()
            .flat_map(|(_, _, errors)| errors.clone())
            .map(|e| (e.row, e.field, e.code, e.constraint))
            .collect();
        (status, counts, errors)
    }

    #[tokio::test]
    async fn job_menyimpan_dengan_audit_dan_melaporkan_duplikat_dilewati() {
        let body = stored_body("skip", vec![choice("Soal 1", true), choice("Soal 1", true)]).await;
        let skipped = Duplicate {
            number: 2,
            matched: DuplicateMatch::Exact,
            of: DuplicateOf::File { number: 1 },
        };
        let store = Store {
            import_outcome: Some(ImportSaved::Saved {
                created: 1,
                skipped: vec![skipped],
            }),
            ..Store::default()
        };
        let infra = Infra {
            file: Some(body),
            ..Infra::default()
        };
        run(&store, &infra).await.unwrap();

        let imports = store.imports.lock().unwrap();
        let (items, mode) = &imports[0];
        assert_eq!(*mode, DuplicateMode::Skip);
        assert_eq!(items.len(), 2);
        for item in items {
            assert_eq!(item.question.package_id, PACKAGE);
            assert_eq!(item.question.created_by, GURU);
            assert_eq!(item.audit.action, AuditAction::QuestionCreate);
            assert_eq!(item.audit.resource_id, Some(item.question.id.to_string()));
            assert_eq!(item.audit.details["import_job_id"], json!(JOB.to_string()));
            assert_eq!(item.audit.details["package_id"], json!(PACKAGE.to_string()));
            assert_eq!(item.audit.ip, Some("10.0.0.7".parse().unwrap()));
        }
        let (status, counts, errors) = last(&infra);
        assert_eq!(status, JobStatus::Succeeded);
        assert_eq!((counts.processed, counts.created, counts.failed), (2, 1, 1));
        assert_eq!(
            errors,
            [(
                2,
                "questions".to_owned(),
                "duplicates".to_owned(),
                Some("exact".to_owned())
            )]
        );
        assert_eq!(*infra.deleted.lock().unwrap(), [storage_key(TENANT, JOB)]);
    }

    #[tokio::test]
    async fn job_gagal_bila_duplikat_baru_paket_terkunci_atau_wacana_hilang() {
        let body = stored_body("", vec![choice("Soal 1", true), choice("Soal 2", true)]).await;
        let cases = [
            (
                ImportSaved::Rejected(vec![Duplicate {
                    number: 1,
                    matched: DuplicateMatch::Similar,
                    of: DuplicateOf::Existing {
                        id: QuestionId::from_uuid(Uuid::from_u128(30)),
                        number: 1,
                    },
                }]),
                (1, "questions", "duplicates", Some("similar")),
            ),
            (
                ImportSaved::Locked,
                (0, "package_id", "package_locked", None),
            ),
            (ImportSaved::NotFound, (0, "package_id", "not_found", None)),
            (
                ImportSaved::PassageUnavailable { number: 2 },
                (2, "passage_id", "invalid", None),
            ),
        ];
        for (outcome, (row, field, code, constraint)) in cases {
            let store = Store {
                import_outcome: Some(outcome),
                ..Store::default()
            };
            let infra = Infra {
                file: Some(body.clone()),
                ..Infra::default()
            };
            run(&store, &infra).await.unwrap();
            let (status, counts, errors) = last(&infra);
            assert_eq!(status, JobStatus::Failed);
            assert_eq!((counts.created, counts.failed), (0, 1));
            assert_eq!(
                errors,
                [(
                    row,
                    field.to_owned(),
                    code.to_owned(),
                    constraint.map(str::to_owned)
                )]
            );
        }
    }

    #[tokio::test]
    async fn job_memvalidasi_ulang_tanpa_menyimpan() {
        let body = stored_body(
            "",
            vec![
                choice(&format!("![](media:{MEDIA})"), true),
                choice("Soal 2", true),
            ],
        )
        .await;
        // Media dihapus setelah request diterima.
        let store = Store {
            missing: vec![domain::media::MediaAssetId::from_uuid(
                Uuid::parse_str(MEDIA).unwrap(),
            )],
            ..Store::default()
        };
        let infra = Infra {
            file: Some(body),
            ..Infra::default()
        };
        run(&store, &infra).await.unwrap();
        assert!(store.imports.lock().unwrap().is_empty());
        let (status, counts, errors) = last(&infra);
        assert_eq!(status, JobStatus::Failed);
        assert_eq!((counts.processed, counts.failed), (2, 1));
        assert_eq!(
            errors,
            [(1, "content".to_owned(), "invalid".to_owned(), None)]
        );

        // Berkas yang tidak terbaca menggagalkan job tanpa laporan per soal.
        let infra = Infra {
            file: Some(b"bukan json".to_vec()),
            ..Infra::default()
        };
        assert!(matches!(
            run(&store, &infra).await,
            Err(QuestionImportFailure::BadPayload)
        ));
        assert_eq!(last(&infra).0, JobStatus::Failed);
        assert_eq!(infra.deleted.lock().unwrap().len(), 1);
    }
}
