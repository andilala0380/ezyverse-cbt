use std::collections::HashMap;
use std::net::Ipv4Addr;
use std::sync::Mutex;
use std::time::Duration;

use domain::identity::{SessionId, UserStatus};
use domain::sheet_import::{Cell, RawRow, SheetColumn, XLSX_CONTENT_TYPE};
use domain::staff::StaffUsername;
use shared::error::ErrorCode;
use time::OffsetDateTime;

use super::*;
use crate::ports::authz::{Action, EffectivePermissions};
use crate::ports::job_runs::{IdempotentRequest, JobCounts, JobRowError, NewJobRun};
use crate::ports::job_runs::{Replay, StartOutcome};
use crate::ports::realtime::Event;
use crate::ports::staff::{Staff, StaffQuery, UpdatedStaff};
use crate::ports::storage::{ObjectInfo, PutError, StreamError};

const TENANT: TenantId = TenantId::from_uuid(Uuid::from_u128(1));
const IMPORTER: UserId = UserId::from_uuid(Uuid::from_u128(2));
const EXISTING: UserId = UserId::from_uuid(Uuid::from_u128(4));
const JOB: Uuid = Uuid::from_u128(5);
const KEY: Uuid = Uuid::from_u128(6);
const SESSION: SessionId = SessionId::from_uuid(Uuid::from_u128(7));
const XLSX: &[u8] = b"PK\x03\x04isi-berkas-uji";

type Row<'a> = (&'a str, &'a str, &'a str);
/// `(baris, field, kode, batasan)`.
type Reported = (u32, String, String, Option<String>);

fn row(number: u32, username: &str, role: &str, password: &str) -> RawRow<Column> {
    let mut row = RawRow::new(number);
    for (column, text) in [
        (Column::Username, username),
        (Column::Nama, "Staf Uji"),
        (Column::Peran, role),
        (Column::Password, password),
    ] {
        row.set(column, Cell::from_text(text));
    }
    row
}

/// Baris `(username, peran, password)` mulai nomor 2.
fn rows(list: &[Row<'_>]) -> Vec<RawRow<Column>> {
    (2..)
        .zip(list)
        .map(|(number, (username, role, password))| row(number, username, role, password))
        .collect()
}

fn run_row(status: JobStatus) -> JobRun {
    JobRun {
        id: JOB,
        kind: JOB_KIND.to_owned(),
        created_by: IMPORTER,
        status,
        total: 0,
        counts: JobCounts::default(),
        errors: Vec::new(),
        created_at: OffsetDateTime::UNIX_EPOCH,
        updated_at: OffsetDateTime::UNIX_EPOCH,
    }
}

fn account(id: UserId, username: &str, role: UserRole) -> Staff {
    Staff {
        id,
        username: username.to_owned(),
        name: None,
        role,
        status: UserStatus::Active,
        primary: false,
        created_at: OffsetDateTime::UNIX_EPOCH,
        updated_at: OffsetDateTime::UNIX_EPOCH,
    }
}

#[derive(Default)]
struct Fake {
    allow: Vec<&'static str>,
    suspended_on: Option<&'static str>,
    authorized: Mutex<Vec<&'static str>>,
    rows: Vec<RawRow<Column>>,
    replay: Option<Replay>,
    owners: HashMap<&'static str, StaffUsernameOwner>,
    rejected: Option<CreateStaffOutcome>,
    refusal: Option<StaffRefusal>,
    /// Akun [`EXISTING`] memegang peran terkunci.
    locked: bool,
    objects: Mutex<Vec<String>>,
    deleted: Mutex<Vec<String>>,
    started: Mutex<Vec<NewJobRun>>,
    records: Mutex<Vec<(JobStatus, JobCounts, Vec<JobRowError>)>>,
    hashed: Mutex<Vec<String>>,
    created: Mutex<Vec<(NewStaff, AuditEntry)>>,
    patches: Mutex<Vec<(UserId, StaffPatch, AuditEntry)>>,
    logged_out: Mutex<Vec<(UserId, SessionId)>>,
}

impl Authorizer for &Fake {
    async fn authorize(&self, _: &Principal, action: Action, _: &Resource) -> Result<(), AppError> {
        self.authorized.lock().unwrap().push(action.key);
        if self.allow.contains(&action.key) {
            return Ok(());
        }
        let reason = if self.suspended_on == Some(action.key) {
            DenyReason::TenantSuspended
        } else {
            DenyReason::Forbidden
        };
        Err(AppError::Forbidden {
            reason,
            details: Value::Null,
        })
    }

    async fn effective_permissions(&self, _: &Principal) -> Result<EffectivePermissions, AppError> {
        unreachable!()
    }
}

impl SheetReader<Column> for &Fake {
    async fn read(&self, _: Vec<u8>, max_rows: usize) -> Result<Vec<RawRow<Column>>, SheetError> {
        assert_eq!(max_rows, MAX_IMPORT_ROWS);
        Ok(self.rows.clone())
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
        _: B,
    ) -> Result<u64, PutError> {
        assert_eq!(content_type, XLSX_CONTENT_TYPE);
        self.objects.lock().unwrap().push(key.to_owned());
        Ok(0)
    }

    async fn get_stream(&self, _: &str) -> Result<Option<Bytes>, StoragePortError> {
        Ok(Some(Bytes(Some(XLSX.to_vec()))))
    }

    async fn get_range(
        &self,
        _: &str,
        _: domain::media::ByteRange,
    ) -> Result<Option<Bytes>, StoragePortError> {
        unreachable!()
    }

    async fn delete(&self, key: &str) -> Result<(), StoragePortError> {
        self.deleted.lock().unwrap().push(key.to_owned());
        Ok(())
    }

    async fn head(&self, _: &str) -> Result<Option<ObjectInfo>, StoragePortError> {
        unreachable!()
    }
}

impl TenantJobs for &Fake {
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
        assert_eq!((request.key, request.route), (KEY, ROUTE));
        self.started.lock().unwrap().push(job.clone());
        Ok(StartOutcome::Started)
    }

    async fn begin(&self, _: TenantId, _: Uuid) -> Result<Option<JobRun>, JobRunError> {
        Ok(Some(run_row(JobStatus::Running)))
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
        unreachable!()
    }
}

impl StaffStore for &Fake {
    async fn list(&self, _: TenantId, _: &StaffQuery) -> Result<Vec<Staff>, StaffPortError> {
        unreachable!()
    }

    async fn username_owner(
        &self,
        _: TenantId,
        username: &StaffUsername,
    ) -> Result<StaffUsernameOwner, StaffPortError> {
        Ok(self
            .owners
            .get(username.as_str())
            .copied()
            .unwrap_or(StaffUsernameOwner::Nobody))
    }

    async fn create(
        &self,
        _: TenantId,
        staff: &NewStaff,
        audit: &AuditEntry,
    ) -> Result<CreateStaffOutcome, StaffPortError> {
        if let Some(rejected) = &self.rejected {
            return Ok(rejected.clone());
        }
        self.created
            .lock()
            .unwrap()
            .push((staff.clone(), audit.clone()));
        Ok(CreateStaffOutcome::Created(Box::new(account(
            staff.id,
            staff.username.as_str(),
            staff.role,
        ))))
    }

    async fn update(
        &self,
        _: TenantId,
        id: UserId,
        patch: &StaffPatch,
        locked_allowed: bool,
        audit: &AuditEntry,
    ) -> Result<Result<UpdatedStaff, StaffRefusal>, StaffPortError> {
        if let Some(refusal) = self.refusal {
            return Ok(Err(refusal));
        }
        if self.locked && !locked_allowed {
            return Ok(Err(StaffRefusal::LockedRole));
        }
        self.patches
            .lock()
            .unwrap()
            .push((id, patch.clone(), audit.clone()));
        Ok(Ok(UpdatedStaff {
            staff: account(id, "lama", UserRole::Guru),
            revoked: patch.password_hash.iter().map(|_| SESSION).collect(),
        }))
    }

    async fn delete(
        &self,
        _: TenantId,
        _: UserId,
        _: bool,
        _: &AuditEntry,
    ) -> Result<Result<Vec<SessionId>, StaffRefusal>, StaffPortError> {
        unreachable!()
    }
}

impl Passwords for &Fake {
    fn generate(&self) -> String {
        unreachable!("import tidak membuat password (Q-143)")
    }

    async fn hash(&self, password: String) -> Result<String, PlatformPortError> {
        let hash = format!("hash:{password}");
        self.hashed.lock().unwrap().push(password);
        Ok(hash)
    }
}

impl RevocationCache for &Fake {
    async fn mark(&self, _: TenantId, _: SessionId, _: Duration) {}

    async fn is_marked(&self, _: TenantId, _: SessionId) -> Option<bool> {
        unreachable!()
    }

    async fn allow_answers(&self, _: TenantId, _: SessionId, _: Duration) {}

    async fn answers_allowed(&self, _: TenantId, _: SessionId) -> bool {
        unreachable!()
    }
}

impl EventPublisher for &Fake {
    async fn publish(&self, tenant: TenantId, event: &Event) {
        assert_eq!(tenant, TENANT);
        if let Event::ForceLogout { user, session } = event {
            self.logged_out.lock().unwrap().push((*user, *session));
        }
    }
}

async fn start(fake: &Fake) -> Result<Uuid, AppError> {
    let who = Principal {
        tenant: TENANT,
        user: IMPORTER,
        session: SessionId::from_uuid(Uuid::from_u128(3)),
        impersonating: false,
        client_ip: IpAddr::V4(Ipv4Addr::LOCALHOST),
    };
    let use_case = StartStaffImport::new(fake, fake, fake, fake);
    let permit = use_case.permit(&who).await?;
    permit.start(KEY, Bytes(Some(XLSX.to_vec()))).await
}

async fn run(fake: &Fake, locked_allowed: bool) -> Result<(), StaffImportFailure> {
    let payload = json!({ "ip": "127.0.0.1", "locked_allowed": locked_allowed });
    run_with(fake, &payload).await
}

async fn run_with(fake: &Fake, payload: &Value) -> Result<(), StaffImportFailure> {
    let notice = RevocationNotice::new(fake, fake, Duration::from_secs(60));
    RunStaffImport::new(fake, fake, fake, fake, fake, notice, fake)
        .run(Some(TENANT), JOB, payload)
        .await
}

/// Angka akhir dan semua galat `(baris, field, kode, batasan)`.
fn report(fake: &Fake) -> (JobStatus, JobCounts, Vec<Reported>) {
    let records = fake.records.lock().unwrap();
    let (status, counts, _) = records.last().expect("catatan akhir");
    let errors = records
        .iter()
        .flat_map(|(_, _, errors)| errors.clone())
        .map(|e| (e.row, e.field, e.code, e.constraint))
        .collect();
    (*status, *counts, errors)
}

fn error(row: u32, field: Column, code: &str) -> Reported {
    (row, field.name().to_owned(), code.to_owned(), None)
}

#[tokio::test]
async fn hak_kelola_akses_diperiksa_saat_unggah_dan_disimpan_di_payload() {
    for (allow, locked_allowed) in [
        (vec!["users:manage", "access:manage"], true),
        (vec!["users:manage"], false),
    ] {
        let fake = Fake {
            allow,
            rows: rows(&[("budi", "guru", "rahasia-guru")]),
            ..Fake::default()
        };
        let id = start(&fake).await.expect("job dibuat");
        assert_eq!(
            *fake.authorized.lock().unwrap(),
            ["users:manage", "access:manage"]
        );
        let started = fake.started.lock().unwrap();
        assert_eq!((started[0].id, started[0].kind), (id, "import_staff"));
        assert_eq!((started[0].total, started[0].created_by), (1, IMPORTER));
        assert_eq!(
            started[0].payload,
            json!({ "ip": "127.0.0.1", "locked_allowed": locked_allowed })
        );
        assert_eq!(*fake.objects.lock().unwrap(), [storage_key(TENANT, id)]);
    }
}

#[tokio::test]
async fn tanpa_izin_ditangguhkan_atau_diulang_tidak_membuat_job() {
    let denied = Fake::default();
    let err = start(&denied).await.expect_err("tanpa users:manage");
    assert_eq!(err.code(), ErrorCode::Forbidden);
    assert_eq!(*denied.authorized.lock().unwrap(), ["users:manage"]);

    // Hanya `forbidden` yang berarti "tanpa access:manage"; penolakan lain menghentikan unggahan.
    let suspended = Fake {
        allow: vec!["users:manage"],
        suspended_on: Some("access:manage"),
        ..Fake::default()
    };
    let err = start(&suspended).await.expect_err("ditangguhkan");
    assert_eq!(err.code(), ErrorCode::TenantSuspended);

    let replayed = Fake {
        allow: vec!["users:manage"],
        replay: Some(Replay::Same(json!({ "job_id": JOB.to_string() }))),
        ..Fake::default()
    };
    assert_eq!(start(&replayed).await.ok(), Some(JOB));
    for fake in [&denied, &suspended, &replayed] {
        assert!(fake.started.lock().unwrap().is_empty());
        assert!(fake.objects.lock().unwrap().is_empty());
    }
}

#[tokio::test]
async fn akun_baru_dibuat_dan_akun_lama_diperbarui_tanpa_mengubah_peran() {
    let staff = StaffUsernameOwner::Staff {
        id: EXISTING,
        role: UserRole::Guru,
    };
    let fake = Fake {
        rows: rows(&[
            ("baru", "Pengawas", "rahasia-baru"),
            ("lama", "guru", "rahasia-lama"),
            ("tanpa.peran", "", ""),
        ]),
        owners: HashMap::from([("lama", staff), ("tanpa.peran", staff)]),
        ..Fake::default()
    };
    run(&fake, false).await.expect("selesai");

    let created = fake.created.lock().unwrap();
    let (new, audit) = &created[0];
    assert_eq!(created.len(), 1);
    assert_eq!(new.username.as_str(), "baru");
    assert_eq!(new.role, UserRole::Pengawas);
    assert_eq!(new.password_hash, "hash:rahasia-baru");
    assert_eq!(new.created_by, IMPORTER);
    assert_eq!(audit.details["role"], "pengawas");
    assert_eq!(audit.details["import_job_id"], json!(JOB.to_string()));

    let patches = fake.patches.lock().unwrap();
    assert_eq!(patches.len(), 2);
    let (id, patch, audit) = &patches[0];
    assert_eq!((*id, patch.active), (EXISTING, None));
    assert_eq!(patch.name.as_ref().map(|n| n.as_str()), Some("Staf Uji"));
    assert_eq!(patch.password_hash.as_deref(), Some("hash:rahasia-lama"));
    assert_eq!(audit.details["password_changed"], true);
    assert_eq!(audit.details["import_job_id"], json!(JOB.to_string()));
    assert_eq!(patches[1].1.password_hash, None);
    // Hanya akun yang passwordnya diganti yang kehilangan sesi.
    assert_eq!(*fake.logged_out.lock().unwrap(), [(EXISTING, SESSION)]);

    let (status, counts, errors) = report(&fake);
    assert_eq!(status, JobStatus::Succeeded);
    assert_eq!((counts.created, counts.updated, counts.failed), (1, 2, 0));
    assert_eq!(errors, []);
    assert_eq!(*fake.deleted.lock().unwrap(), [storage_key(TENANT, JOB)]);
    for (_, audit) in created.iter() {
        assert!(!format!("{audit:?}").contains("rahasia"));
    }
}

#[tokio::test]
async fn baris_yang_ditolak_dilaporkan_dan_baris_lain_tetap_disimpan() {
    let fake = Fake {
        rows: rows(&[
            ("tanpa.isi", "", ""),
            ("siswa.a", "guru", "rahasia-1"),
            ("terhapus", "guru", "rahasia-2"),
            ("lama", "proktor", "rahasia-3"),
            ("admin.baru", "Admin Sekolah", "rahasia-4"),
            ("salah", "kepala", "123"),
            ("budi", "guru", "rahasia-5"),
            ("BUDI", "guru", "rahasia-6"),
        ]),
        owners: HashMap::from([
            ("siswa.a", StaffUsernameOwner::Student),
            ("terhapus", StaffUsernameOwner::DeletedStaff),
            (
                "lama",
                StaffUsernameOwner::Staff {
                    id: EXISTING,
                    role: UserRole::Guru,
                },
            ),
        ]),
        ..Fake::default()
    };
    run(&fake, false).await.expect("selesai");
    let (status, counts, errors) = report(&fake);
    assert_eq!(status, JobStatus::Succeeded);
    assert_eq!((counts.processed, counts.created), (8, 1));
    assert_eq!((counts.updated, counts.failed), (0, 7));
    assert_eq!(
        errors,
        [
            error(2, Column::Peran, "required"),
            error(2, Column::Password, "required"),
            error(3, Column::Username, "role_conflict"),
            error(4, Column::Username, "taken"),
            error(5, Column::Peran, "role_change_not_allowed"),
            error(6, Column::Peran, "forbidden"),
            error(7, Column::Peran, "invalid"),
            error(7, Column::Password, "invalid"),
            error(9, Column::Username, "duplicate_in_file"),
        ]
    );
    // Password baris yang ditolak tidak sempat di-hash.
    assert_eq!(*fake.hashed.lock().unwrap(), ["rahasia-5"]);
}

#[tokio::test]
async fn admin_dan_akun_terkunci_butuh_kelola_akses() {
    let fake = |locked| Fake {
        rows: rows(&[
            ("lama", "", "rahasia-lama"),
            ("admin.baru", "admin_sekolah", "rahasia-baru"),
        ]),
        owners: HashMap::from([(
            "lama",
            StaffUsernameOwner::Staff {
                id: EXISTING,
                role: UserRole::Operator,
            },
        )]),
        locked,
        ..Fake::default()
    };
    let without = fake(true);
    run(&without, false).await.expect("selesai");
    assert_eq!(
        report(&without).2,
        [
            error(2, Column::Username, "forbidden"),
            error(3, Column::Peran, "forbidden"),
        ]
    );
    assert!(without.logged_out.lock().unwrap().is_empty());

    let with = fake(true);
    run(&with, true).await.expect("selesai");
    let (_, counts, errors) = report(&with);
    assert_eq!((counts.created, counts.updated), (1, 1));
    assert_eq!(errors, []);
}

#[tokio::test]
async fn batasan_rbac_menjadi_galat_baris_dan_data_rusak_menggagalkan_job() {
    let fake = |outcome| Fake {
        rows: rows(&[("budi", "guru", "rahasia-guru")]),
        rejected: Some(outcome),
        ..Fake::default()
    };
    let full = fake(CreateStaffOutcome::NotAssigned(AssignOutcome::MaxActive));
    run(&full, true).await.expect("selesai");
    let mut expected = error(2, Column::Peran, "constraint_violation");
    expected.3 = Some("cardinality_max_active".to_owned());
    assert_eq!(report(&full).2, [expected]);

    let raced = fake(CreateStaffOutcome::UsernameTaken);
    run(&raced, true).await.expect("selesai");
    assert_eq!(report(&raced).2, [error(2, Column::Username, "taken")]);

    let broken = fake(CreateStaffOutcome::NotAssigned(AssignOutcome::RoleNotFound));
    let err = run(&broken, true).await.expect_err("gagal");
    assert!(matches!(err, StaffImportFailure::Assignment(_)));
    assert_eq!(report(&broken).0, JobStatus::Failed);
    assert_eq!(*broken.deleted.lock().unwrap(), [storage_key(TENANT, JOB)]);
}

#[tokio::test]
async fn payload_tanpa_izin_tersimpan_ditolak() {
    let fake = Fake {
        rows: rows(&[("budi", "guru", "rahasia-guru")]),
        ..Fake::default()
    };
    let err = run_with(&fake, &json!({ "ip": "127.0.0.1" }))
        .await
        .expect_err("payload tidak sah");
    assert!(matches!(err, StaffImportFailure::BadPayload));
    assert!(fake.created.lock().unwrap().is_empty());
}

#[tokio::test]
async fn job_yang_ditinggalkan_menghapus_berkas() {
    let fake = Fake::default();
    let notice = RevocationNotice::new(&fake, &fake, Duration::from_secs(60));
    RunStaffImport::new(&fake, &fake, &fake, &fake, &fake, notice, &fake)
        .abandon(Some(TENANT), JOB)
        .await
        .expect("ditandai");
    assert_eq!(*fake.deleted.lock().unwrap(), [storage_key(TENANT, JOB)]);
}
