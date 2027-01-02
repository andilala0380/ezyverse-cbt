use std::collections::HashSet;
use std::net::{IpAddr, Ipv4Addr};
use std::sync::Mutex;
use std::time::Duration;

use domain::authz::constraints::ConstraintCode;
use domain::identity::UserStatus;
use domain::tenant::TenantId;
use serde_json::Value;
use shared::error::{DenyReason, ErrorCode};
use time::OffsetDateTime;

use super::*;
use crate::ports::authz::EffectivePermissions;
use crate::ports::identity::PortError;
use crate::ports::platform::PlatformPortError;
use crate::ports::rbac::AssignOutcome;
use crate::ports::realtime::Event;
use crate::ports::staff::{StaffUsernameOwner, UpdatedStaff};

const TENANT: TenantId = TenantId::from_uuid(Uuid::from_u128(1));
const ADMIN: UserId = UserId::from_uuid(Uuid::from_u128(2));
const STAFF: UserId = UserId::from_uuid(Uuid::from_u128(12));
const SESSION: SessionId = SessionId::from_uuid(Uuid::from_u128(13));

fn principal() -> Principal {
    Principal {
        tenant: TENANT,
        user: ADMIN,
        session: SessionId::from_uuid(Uuid::from_u128(3)),
        impersonating: false,
        client_ip: IpAddr::V4(Ipv4Addr::LOCALHOST),
    }
}

fn row(name: Option<&str>, username: &str) -> Staff {
    Staff {
        id: STAFF,
        username: username.to_owned(),
        name: name.map(str::to_owned),
        role: UserRole::Guru,
        status: UserStatus::Active,
        primary: false,
        created_at: OffsetDateTime::UNIX_EPOCH,
        updated_at: OffsetDateTime::UNIX_EPOCH,
    }
}

#[derive(Default)]
struct Fake {
    allow: Vec<&'static str>,
    authorized: Mutex<Vec<&'static str>>,
    hashed: Mutex<Vec<String>>,
    queries: Mutex<Vec<StaffQuery>>,
    created: Mutex<Vec<(NewStaff, AuditEntry)>>,
    /// `(patch, locked_allowed, audit)`; `None` = hapus.
    writes: Mutex<Vec<(Option<StaffPatch>, bool, AuditEntry)>>,
    logged_out: Mutex<Vec<(UserId, SessionId)>>,
    rows: Vec<Staff>,
    /// Username yang terkunci.
    locked: Vec<&'static str>,
    rejected: Option<CreateStaffOutcome>,
    refusal: Option<StaffRefusal>,
}

impl Authorizer for &Fake {
    async fn authorize(&self, _: &Principal, action: Action, _: &Resource) -> Result<(), AppError> {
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

    async fn effective_permissions(&self, _: &Principal) -> Result<EffectivePermissions, AppError> {
        unreachable!()
    }
}

impl Passwords for &Fake {
    fn generate(&self) -> String {
        "buatan-server".to_owned()
    }

    async fn hash(&self, password: String) -> Result<String, PlatformPortError> {
        self.hashed.lock().unwrap().push(password);
        Ok("$argon2id$uji".to_owned())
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
    async fn publish(&self, _: TenantId, event: &Event) {
        if let Event::ForceLogout { user, session } = event {
            self.logged_out.lock().unwrap().push((*user, *session));
        }
    }
}

impl LoginLocks for &Fake {
    async fn locked(
        &self,
        _: TenantId,
        usernames: &[String],
    ) -> Result<HashSet<String>, PortError> {
        Ok(usernames
            .iter()
            .filter(|username| self.locked.contains(&username.as_str()))
            .cloned()
            .collect())
    }

    async fn all_locked(&self, _: TenantId) -> Result<HashSet<String>, PortError> {
        Ok(self.locked.iter().map(|name| (*name).to_owned()).collect())
    }
}

impl Fake {
    fn refuse(&self, locked_allowed: bool) -> Result<(), StaffRefusal> {
        match self.refusal {
            Some(StaffRefusal::LockedRole) if locked_allowed => Ok(()),
            Some(refusal) => Err(refusal),
            None => Ok(()),
        }
    }
}

impl StaffStore for &Fake {
    async fn list(&self, _: TenantId, query: &StaffQuery) -> Result<Vec<Staff>, StaffPortError> {
        self.queries.lock().unwrap().push(query.clone());
        Ok(self.rows.clone())
    }

    async fn username_owner(
        &self,
        _: TenantId,
        _: &StaffUsername,
    ) -> Result<StaffUsernameOwner, StaffPortError> {
        unreachable!("hanya dipakai import")
    }

    async fn create(
        &self,
        _: TenantId,
        staff: &NewStaff,
        audit: &AuditEntry,
    ) -> Result<CreateStaffOutcome, StaffPortError> {
        self.created
            .lock()
            .unwrap()
            .push((staff.clone(), audit.clone()));
        Ok(self.rejected.clone().unwrap_or_else(|| {
            CreateStaffOutcome::Created(Box::new(row(
                Some(staff.name.as_str()),
                staff.username.as_str(),
            )))
        }))
    }

    async fn update(
        &self,
        _: TenantId,
        _: UserId,
        patch: &StaffPatch,
        locked_allowed: bool,
        audit: &AuditEntry,
    ) -> Result<Result<UpdatedStaff, StaffRefusal>, StaffPortError> {
        self.writes
            .lock()
            .unwrap()
            .push((Some(patch.clone()), locked_allowed, audit.clone()));
        Ok(self.refuse(locked_allowed).map(|()| UpdatedStaff {
            staff: row(Some("Budi"), "budi"),
            revoked: vec![SESSION],
        }))
    }

    async fn delete(
        &self,
        _: TenantId,
        _: UserId,
        locked_allowed: bool,
        audit: &AuditEntry,
    ) -> Result<Result<Vec<SessionId>, StaffRefusal>, StaffPortError> {
        self.writes
            .lock()
            .unwrap()
            .push((None, locked_allowed, audit.clone()));
        Ok(self.refuse(locked_allowed).map(|()| vec![SESSION]))
    }
}

fn manager(allow: &[&'static str]) -> Fake {
    Fake {
        allow: allow.to_vec(),
        ..Fake::default()
    }
}

fn staff(fake: &Fake) -> ManageStaff<&Fake, &Fake, &Fake, &Fake, &Fake, &Fake> {
    let notice = RevocationNotice::new(fake, fake, Duration::from_secs(60));
    ManageStaff::new(fake, fake, notice, fake, fake)
}

fn input(role: &str) -> CreateStaffInput {
    CreateStaffInput {
        username: " budi.santoso ".to_owned(),
        name: " Budi Santoso ".to_owned(),
        role: role.to_owned(),
        password: Some("rahasia-guru".to_owned()),
    }
}

fn fields(err: &AppError) -> Vec<(String, String)> {
    match err {
        AppError::Validation { fields, .. } => fields
            .iter()
            .map(|f| (f.field.clone(), f.code.clone()))
            .collect(),
        _ => panic!("bukan galat validasi: {err:?}"),
    }
}

fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
    list.iter()
        .map(|(f, c)| ((*f).to_owned(), (*c).to_owned()))
        .collect()
}

/// `details.permission` pada `forbidden`, atau `details.constraint` pada `constraint_violation`.
fn detail(err: &AppError, key: &str) -> Option<Value> {
    match err {
        AppError::Forbidden { details, .. } | AppError::Conflict { details, .. } => {
            details.get(key).cloned()
        }
        _ => None,
    }
}

#[tokio::test]
async fn izin_dicek_sebelum_masukan() {
    let fake = manager(&["users:view"]);
    let staff = staff(&fake);
    staff
        .list(&principal(), ListStaffInput::default())
        .await
        .expect("lihat");
    for err in [
        staff
            .create(&principal(), CreateStaffInput::default())
            .await
            .expect_err("buat"),
        staff
            .update(&principal(), STAFF, UpdateStaffInput::default())
            .await
            .expect_err("ubah"),
        staff.delete(&principal(), STAFF).await.expect_err("hapus"),
    ] {
        assert_eq!(detail(&err, "permission"), Some(json!("users:manage")));
    }
    assert!(fake.created.lock().unwrap().is_empty());
    assert!(fake.writes.lock().unwrap().is_empty());
}

#[tokio::test]
async fn masukan_buat_divalidasi_sekaligus() {
    let fake = manager(&["users:manage"]);
    let staff = staff(&fake);
    let err = staff
        .create(&principal(), CreateStaffInput::default())
        .await
        .expect_err("kosong");
    assert_eq!(
        fields(&err),
        pairs(&[
            ("username", "required"),
            ("name", "required"),
            ("role", "required")
        ])
    );
    let err = staff
        .create(
            &principal(),
            CreateStaffInput {
                username: "b!".to_owned(),
                name: "x".repeat(101),
                role: "siswa".to_owned(),
                password: Some("1234567".to_owned()),
            },
        )
        .await
        .expect_err("tidak sah");
    assert_eq!(
        fields(&err),
        pairs(&[
            ("username", "invalid"),
            ("name", "invalid"),
            ("role", "invalid"),
            ("password", "invalid")
        ])
    );
    assert!(fake.hashed.lock().unwrap().is_empty());
}

#[tokio::test]
async fn password_buatan_server_tampil_sekali_dan_yang_diketik_tidak() {
    let fake = manager(&["users:manage"]);
    let staff = staff(&fake);
    let typed = staff
        .create(&principal(), input("guru"))
        .await
        .expect("diketik");
    assert_eq!(typed.generated_password, None);
    for password in [None, Some(String::new())] {
        let made = staff
            .create(
                &principal(),
                CreateStaffInput {
                    password,
                    ..input("guru")
                },
            )
            .await
            .expect("dibuat server");
        assert_eq!(made.generated_password.as_deref(), Some("buatan-server"));
        assert!(!format!("{made:?}").contains("buatan-server"));
    }
    assert_eq!(
        *fake.hashed.lock().unwrap(),
        ["rahasia-guru", "buatan-server", "buatan-server"]
    );
    let created = fake.created.lock().unwrap();
    let (new, audit) = &created[0];
    assert_eq!(new.username.as_str(), "budi.santoso");
    assert_eq!(new.name.as_str(), "Budi Santoso");
    assert_eq!(audit.action, AuditAction::UserCreate);
    assert_eq!(
        Value::Object(audit.details.clone()),
        json!({ "role": "guru" })
    );
    assert!(!format!("{:?}", input("guru")).contains("rahasia-guru"));
}

#[tokio::test]
async fn akun_admin_sekolah_butuh_access_manage() {
    let fake = manager(&["users:manage"]);
    let err = staff(&fake)
        .create(&principal(), input("admin_sekolah"))
        .await
        .expect_err("naik hak");
    assert_eq!(detail(&err, "permission"), Some(json!("access:manage")));
    assert!(fake.created.lock().unwrap().is_empty());

    let fake = manager(&["users:manage", "access:manage"]);
    staff(&fake)
        .create(&principal(), input("admin_sekolah"))
        .await
        .expect("admin");
}

#[tokio::test]
async fn akun_berperan_terkunci_hanya_diubah_pemegang_access_manage() {
    let patch = || UpdateStaffInput {
        password: Some("password-baru".to_owned()),
        ..UpdateStaffInput::default()
    };
    let fake = Fake {
        refusal: Some(StaffRefusal::LockedRole),
        ..manager(&["users:manage"])
    };
    let limited = staff(&fake);
    for err in [
        limited
            .update(&principal(), STAFF, patch())
            .await
            .expect_err("ambil alih"),
        limited
            .delete(&principal(), STAFF)
            .await
            .expect_err("hapus"),
    ] {
        assert_eq!(detail(&err, "permission"), Some(json!("access:manage")));
    }
    assert!(fake.writes.lock().unwrap().iter().all(|(_, ok, _)| !ok));
    assert!(fake.logged_out.lock().unwrap().is_empty());

    let fake = Fake {
        refusal: Some(StaffRefusal::LockedRole),
        ..manager(&["users:manage", "access:manage"])
    };
    let full = staff(&fake);
    full.update(&principal(), STAFF, patch())
        .await
        .expect("ubah");
    full.delete(&principal(), STAFF).await.expect("hapus");
    let allowed: Vec<bool> = fake.writes.lock().unwrap().iter().map(|w| w.1).collect();
    assert_eq!(allowed, [false, true, false, true]);
}

#[tokio::test]
async fn ubah_dan_hapus_memberi_tahu_sesi_yang_dicabut_dan_diaudit_tanpa_password() {
    let fake = manager(&["users:manage"]);
    let staff = staff(&fake);
    let saved = staff
        .update(
            &principal(),
            STAFF,
            UpdateStaffInput {
                name: Some(" Budi ".to_owned()),
                is_active: Some(false),
                password: Some(String::new()),
            },
        )
        .await
        .expect("ubah");
    assert_eq!(saved.generated_password.as_deref(), Some("buatan-server"));
    staff.delete(&principal(), STAFF).await.expect("hapus");
    assert_eq!(
        *fake.logged_out.lock().unwrap(),
        [(STAFF, SESSION), (STAFF, SESSION)]
    );
    let writes = fake.writes.lock().unwrap();
    let (patch, _, audit) = &writes[0];
    let patch = patch.as_ref().expect("patch");
    assert_eq!(patch.name.as_ref().map(StaffName::as_str), Some("Budi"));
    assert_eq!(patch.active, Some(false));
    assert_eq!(audit.action, AuditAction::UserUpdate);
    assert_eq!(
        Value::Object(audit.details.clone()),
        json!({ "is_active": false, "name_changed": true, "password_changed": true })
    );
    assert_eq!(writes[1].2.action, AuditAction::UserDelete);
}

#[tokio::test]
async fn penolakan_store_menjadi_kode_galat() {
    for (rejected, code, constraint) in [
        (
            CreateStaffOutcome::NotAssigned(AssignOutcome::MaxActive),
            ErrorCode::ConstraintViolation,
            Some("cardinality_max_active"),
        ),
        (
            CreateStaffOutcome::UsernameTaken,
            ErrorCode::ValidationFailed,
            None,
        ),
    ] {
        let fake = Fake {
            rejected: Some(rejected),
            ..manager(&["users:manage"])
        };
        let err = staff(&fake)
            .create(&principal(), input("guru"))
            .await
            .expect_err("ditolak");
        assert_eq!(err.code(), code);
        assert_eq!(detail(&err, "constraint"), constraint.map(|c| json!(c)));
    }
    for (refusal, code, constraint) in [
        (StaffRefusal::NotFound, ErrorCode::NotFound, None),
        (
            StaffRefusal::Constraint(ConstraintCode::SelfAccount),
            ErrorCode::ConstraintViolation,
            Some("self_account"),
        ),
        (
            StaffRefusal::Constraint(ConstraintCode::PrimaryAdmin),
            ErrorCode::ConstraintViolation,
            Some("primary_admin"),
        ),
    ] {
        let fake = Fake {
            refusal: Some(refusal),
            ..manager(&["users:manage"])
        };
        let err = staff(&fake)
            .delete(&principal(), STAFF)
            .await
            .expect_err("ditolak");
        assert_eq!(err.code(), code);
        assert_eq!(detail(&err, "constraint"), constraint.map(|c| json!(c)));
    }
}

#[tokio::test]
async fn daftar_bersaringan_dengan_cursor() {
    let fake = Fake {
        rows: vec![row(Some("Ani"), "ani"), row(None, "tu1"), row(None, "tu2")],
        ..manager(&["users:view"])
    };
    let staff = staff(&fake);
    let page = staff
        .list(
            &principal(),
            ListStaffInput {
                q: Some(" a ".to_owned()),
                role: Some("guru".to_owned()),
                is_active: Some("true".to_owned()),
                login_locked: None,
                cursor: None,
                limit: Some(2),
            },
        )
        .await
        .expect("daftar");
    assert_eq!(page.items.len(), 2);
    staff
        .list(
            &principal(),
            ListStaffInput {
                cursor: page.next_cursor,
                ..ListStaffInput::default()
            },
        )
        .await
        .expect("halaman 2");
    let queries = fake.queries.lock().unwrap();
    assert_eq!(
        queries[0],
        StaffQuery {
            search: Some("a".to_owned()),
            role: Some(UserRole::Guru),
            active: Some(true),
            usernames: None,
            after: None,
            fetch: 3,
        }
    );
    assert_eq!(
        queries[1].after,
        Some(StaffKey {
            name: None,
            username: "tu1".to_owned()
        })
    );
    assert_eq!(queries[1].fetch, 26);
}

#[tokio::test]
async fn saringan_tidak_sah_ditolak() {
    let fake = manager(&["users:view"]);
    let err = staff(&fake)
        .list(
            &principal(),
            ListStaffInput {
                q: Some("x".repeat(101)),
                role: Some("siswa".to_owned()),
                is_active: Some("ya".to_owned()),
                login_locked: Some("false".to_owned()),
                cursor: Some("rusak".to_owned()),
                limit: Some(101),
            },
        )
        .await
        .expect_err("tidak sah");
    assert_eq!(
        fields(&err),
        pairs(&[
            ("q", "invalid"),
            ("role", "invalid"),
            ("is_active", "invalid"),
            ("login_locked", "invalid"),
            ("cursor", "invalid"),
            ("limit", "invalid")
        ])
    );
    assert!(fake.queries.lock().unwrap().is_empty());
}

#[tokio::test]
async fn daftar_menandai_dan_menyaring_akun_terkunci() {
    let fake = Fake {
        rows: vec![row(Some("Ani"), "ani"), row(Some("Budi"), "budi")],
        locked: vec!["budi"],
        ..manager(&["users:view"])
    };
    let page = staff(&fake)
        .list(
            &principal(),
            ListStaffInput {
                login_locked: Some("true".to_owned()),
                ..ListStaffInput::default()
            },
        )
        .await
        .expect("daftar");
    let marks: Vec<_> = page
        .items
        .iter()
        .map(|listed| (listed.account.username.as_str(), listed.login_locked))
        .collect();
    assert_eq!(marks, [("ani", false), ("budi", true)]);
    assert_eq!(
        fake.queries.lock().unwrap()[0].usernames,
        Some(vec!["budi".to_owned()])
    );
}
