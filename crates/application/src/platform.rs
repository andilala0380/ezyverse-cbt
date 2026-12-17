//! Konsol platform (PRD 3.2, 4; PLT-01, PLT-04; BE §5.5; F0-18, Q-099 s.d. Q-106): login pengguna
//! platform, kelola tenant, impersonasi, dan pengguna platform.
//!
//! Token tidak dibuat di sini: lapisan `api` menerbitkan token dan memberikan hash refresh token
//! kepada use case, seperti login tenant.

use std::net::IpAddr;
use std::time::Duration;

use domain::audit::{Actor, AuditAction};
use domain::authz::constraints::ConstraintCode;
use domain::identity::{
    LOGIN_FAILURE_WINDOW, LOGIN_LOCK, LOGIN_MAX_FAILURES, UserId, looks_like_password_hash,
};
use domain::platform::{
    IMPERSONATION_DURATION, ImpersonationId, PlatformRole, PlatformSessionId, PlatformUserId,
    PlatformUserStatus,
};
use domain::tenant::{
    EducationLevel, Npsn, PlanId, TenantId, TenantSlug, TenantStatus, TenantTimezone,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use shared::error::{AppError, ConflictCode, DenyReason, FieldError, UnauthorizedCode};
use shared::pagination::Page;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::ports::audit::{AuditEntry, AuditLog, PlatformAuditEntry, PlatformAuditLog};
use crate::ports::platform::{
    ChangeUserOutcome, FirstAdmin, LoginLimits, NewImpersonation, NewPlatformUser, NewTenant,
    Passwords, Plan, PlatformCredential, PlatformIdentity, PlatformPortError, PlatformUser,
    PlatformUserStore, PlatformVerified, RegistryError, RotateOutcome, Tenant, TenantChanges,
    TenantKey, TenantKeys, TenantProvisioner, TenantRegistry, UniqueField, UpdateTenantOutcome,
};
use crate::ports::tenancy::TenantHostCache;
use crate::rbac::violation;
use crate::review::paging;

impl From<PlatformPortError> for AppError {
    fn from(err: PlatformPortError) -> Self {
        AppError::internal(err)
    }
}

impl From<RegistryError> for AppError {
    fn from(err: RegistryError) -> Self {
        AppError::internal(err)
    }
}

fn fields(code: &str, names: &[&str]) -> AppError {
    AppError::validation(
        names
            .iter()
            .map(|field| FieldError {
                field: (*field).to_owned(),
                code: code.to_owned(),
            })
            .collect(),
    )
}

fn unauthorized(code: UnauthorizedCode) -> AppError {
    AppError::Unauthorized { code }
}

/// Entri audit platform tanpa sumber daya dan detail.
fn platform_audit(
    actor: Option<PlatformUserId>,
    action: AuditAction,
    ip: Option<IpAddr>,
) -> PlatformAuditEntry {
    PlatformAuditEntry {
        actor_platform_user_id: actor.map(|id| id.as_uuid()),
        tenant_id: None,
        impersonation_session_id: None,
        action,
        resource_type: None,
        resource_id: None,
        details: serde_json::Map::new(),
        ip,
    }
}

fn on_tenant(mut entry: PlatformAuditEntry, tenant: TenantId) -> PlatformAuditEntry {
    entry.tenant_id = Some(tenant);
    entry.resource_type = Some("tenant".to_owned());
    entry.resource_id = Some(tenant.to_string());
    entry
}

/// Batas login gagal pengguna platform: sama dengan pengguna tenant (Q-099).
pub const PLATFORM_LOGIN_LIMITS: LoginLimits = LoginLimits {
    max_failures: LOGIN_MAX_FAILURES,
    window: LOGIN_FAILURE_WINDOW,
    lock: LOGIN_LOCK,
};

/// Input `POST /auth/login` di host konsol.
#[derive(Debug, Clone)]
pub struct PlatformLoginCmd {
    pub username: String,
    pub password: String,
    pub ip: Option<IpAddr>,
}

/// Sesi baru dari lapisan `api`: ID dan hash refresh token-nya.
#[derive(Debug, Clone)]
pub struct PlatformSessionSecrets {
    pub id: PlatformSessionId,
    pub refresh_hash: String,
    pub ttl: Duration,
}

/// Login, refresh, logout, dan pemeriksaan sesi pengguna platform (Q-099, Q-105).
#[derive(Clone)]
pub struct PlatformAuth<I, U, L> {
    identity: I,
    users: U,
    audit: L,
}

impl<I: PlatformIdentity, U: PlatformUserStore, L: PlatformAuditLog> PlatformAuth<I, U, L> {
    pub fn new(identity: I, users: U, audit: L) -> Self {
        Self {
            identity,
            users,
            audit,
        }
    }

    /// `issue` dipanggil sekali setelah password cocok dan akun boleh masuk; lapisan `api`
    /// menerbitkan refresh token dan mengembalikan ID sesi + hash-nya beserta token (`T`).
    /// Login berhasil dan gagal untuk akun yang ada dicatat di `platform_audit_logs`.
    pub async fn login<T>(
        &self,
        cmd: PlatformLoginCmd,
        issue: impl FnOnce(&PlatformUser) -> Result<(PlatformSessionSecrets, T), AppError> + Send,
    ) -> Result<(PlatformUser, T), AppError> {
        let missing: Vec<&str> = [("username", &cmd.username), ("password", &cmd.password)]
            .into_iter()
            .filter(|(_, value)| value.is_empty())
            .map(|(field, _)| field)
            .collect();
        if !missing.is_empty() {
            return Err(fields("required", &missing));
        }
        // Input berbentuk hash tidak pernah diverifikasi (SEC-009).
        let verified = if looks_like_password_hash(&cmd.password) {
            PlatformVerified::Unknown
        } else {
            self.identity.verify(&cmd.username, cmd.password).await?
        };
        let now = OffsetDateTime::now_utc();
        let locked = |credential: &PlatformCredential| {
            credential.locked_until.is_some_and(|until| until > now)
        };
        let credential = match verified {
            PlatformVerified::Unknown => {
                return Err(unauthorized(UnauthorizedCode::InvalidCredentials));
            }
            // Selama terkunci, password benar pun ditolak (AUTH-02).
            PlatformVerified::Mismatch(credential) | PlatformVerified::Match(credential)
                if locked(&credential) =>
            {
                return Err(AppError::Forbidden {
                    reason: DenyReason::AccountLocked,
                    details: Value::Null,
                });
            }
            PlatformVerified::Mismatch(credential) => {
                let mut audit = platform_audit(
                    Some(credential.user.id),
                    AuditAction::AuthLoginFailed,
                    cmd.ip,
                );
                audit.details.insert(
                    "reason".to_owned(),
                    json!(UnauthorizedCode::InvalidCredentials.code().as_str()),
                );
                self.users
                    .record_login_failure(credential.user.id, PLATFORM_LOGIN_LIMITS, &audit)
                    .await?;
                return Err(unauthorized(UnauthorizedCode::InvalidCredentials));
            }
            PlatformVerified::Match(credential) => credential,
        };
        if credential.user.status != PlatformUserStatus::Active {
            return Err(unauthorized(UnauthorizedCode::InvalidCredentials));
        }
        let user = credential.user;
        let (secrets, issued) = issue(&user)?;
        let mut audit = platform_audit(Some(user.id), AuditAction::AuthLogin, cmd.ip);
        audit.resource_type = Some("platform_session".to_owned());
        audit.resource_id = Some(secrets.id.to_string());
        self.users
            .create_session(
                secrets.id,
                user.id,
                &secrets.refresh_hash,
                secrets.ttl,
                &audit,
            )
            .await?;
        Ok((user, issued))
    }

    /// Rotasi refresh token (BE §8.3). Sesi yang dicabut atau mati → 401 `session_revoked`.
    pub async fn refresh(
        &self,
        session: PlatformSessionId,
        presented_hash: &str,
        next_hash: &str,
        ttl: Duration,
    ) -> Result<PlatformUser, AppError> {
        match self
            .users
            .rotate_session(session, presented_hash, next_hash, ttl)
            .await?
        {
            RotateOutcome::Rotated(user) => Ok(user),
            RotateOutcome::Revoked | RotateOutcome::Dead => {
                Err(unauthorized(UnauthorizedCode::SessionRevoked))
            }
        }
    }

    pub async fn logout(&self, session: PlatformSessionId) -> Result<(), AppError> {
        Ok(self.users.revoke_session(session).await?)
    }

    /// Pemilik sesi aktif beserta perannya saat ini (Q-099); 401 `session_revoked` bila sesi
    /// dicabut, kedaluwarsa, atau akunnya tidak aktif.
    pub async fn authenticate(&self, session: PlatformSessionId) -> Result<PlatformUser, AppError> {
        self.users
            .active_session(session)
            .await?
            .ok_or_else(|| unauthorized(UnauthorizedCode::SessionRevoked))
    }

    /// Pengguna platform, untuk `/auth/me` saat impersonasi (Q-105).
    pub async fn user(&self, id: PlatformUserId) -> Result<PlatformUser, AppError> {
        self.users
            .user(id)
            .await?
            .ok_or_else(|| AppError::not_found("user"))
    }

    /// Penolakan rute konsol karena peran platform (Q-100). Upaya terbaik: kegagalan audit dicatat
    /// di log dan tidak mengubah jawaban 403.
    pub async fn record_denied(
        &self,
        user: PlatformUserId,
        route: &str,
        required: PlatformRole,
        ip: Option<IpAddr>,
    ) {
        let mut audit = platform_audit(Some(user), AuditAction::PlatformForbidden, ip);
        audit.resource_type = Some("route".to_owned());
        audit.resource_id = Some(route.to_owned());
        audit
            .details
            .insert("required_role".to_owned(), json!(required.as_str()));
        if let Err(error) = self.audit.record(&audit).await {
            tracing::error!(%error, "audit penolakan konsol platform gagal ditulis");
        }
    }
}

/// Kunci cursor daftar tenant (PRD 9): waktu dibuat (nanodetik Unix) dan ID.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
struct TenantCursor {
    created_at: i128,
    id: u128,
}

impl TenantCursor {
    fn of(tenant: &Tenant) -> Self {
        Self {
            created_at: tenant.created_at.unix_timestamp_nanos(),
            id: tenant.id.as_uuid().as_u128(),
        }
    }

    fn key(self) -> Option<TenantKey> {
        Some(TenantKey {
            created_at: OffsetDateTime::from_unix_timestamp_nanos(self.created_at).ok()?,
            id: TenantId::from_uuid(Uuid::from_u128(self.id)),
        })
    }
}

/// Body `POST /platform/tenants` (Q-102), belum divalidasi.
#[derive(Debug, Clone, Default)]
pub struct ProvisionCmd {
    pub slug: String,
    pub npsn: String,
    pub name: String,
    pub timezone: String,
    pub education_level: String,
    pub plan_id: String,
    pub admin_username: String,
}

/// Tenant baru beserta password admin pertama, yang hanya dikembalikan sekali (Q-102).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Provisioned {
    pub tenant: Tenant,
    pub admin_username: String,
    pub admin_password: String,
}

/// Body `PATCH /platform/tenants/:id` (Q-104), belum divalidasi; `None` = tidak diubah.
#[derive(Debug, Clone, Default)]
pub struct UpdateTenantCmd {
    pub name: Option<String>,
    pub timezone: Option<String>,
    pub education_level: Option<String>,
    pub plan_id: Option<String>,
    pub status: Option<String>,
}

/// Pengguna platform yang menjalankan aksi konsol.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlatformActor {
    pub user: PlatformUserId,
    pub ip: Option<IpAddr>,
}

fn validate<T, E>(
    value: &str,
    field: &'static str,
    parse: impl FnOnce(&str) -> Result<T, E>,
    errors: &mut Vec<FieldError>,
) -> Option<T> {
    let code = if value.is_empty() {
        "required"
    } else {
        match parse(value) {
            Ok(parsed) => return Some(parsed),
            Err(_) => "invalid",
        }
    };
    errors.push(FieldError {
        field: field.to_owned(),
        code: code.to_owned(),
    });
    None
}

fn non_empty(value: &str) -> Result<String, ()> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        Err(())
    } else {
        Ok(trimmed.to_owned())
    }
}

fn plan_id(value: &str) -> Result<PlanId, uuid::Error> {
    Uuid::parse_str(value).map(PlanId::from_uuid)
}

/// Kelola tenant dari konsol platform (PLT-01, Q-102, Q-104, Q-106). `base_domain` adalah domain
/// induk subdomain bawaan (`{slug}.{base_domain}`, PRD 4.3).
#[derive(Clone)]
pub struct PlatformTenants<R, X, K, W, C, L> {
    registry: R,
    provisioner: X,
    keys: K,
    passwords: W,
    cache: C,
    audit: L,
    base_domain: String,
}

impl<R, X, K, W, C, L> PlatformTenants<R, X, K, W, C, L>
where
    R: TenantRegistry,
    X: TenantProvisioner,
    K: TenantKeys,
    W: Passwords,
    C: TenantHostCache,
    L: PlatformAuditLog,
{
    pub fn new(
        registry: R,
        provisioner: X,
        keys: K,
        passwords: W,
        cache: C,
        audit: L,
        base_domain: &str,
    ) -> Self {
        Self {
            registry,
            provisioner,
            keys,
            passwords,
            cache,
            audit,
            base_domain: base_domain.to_owned(),
        }
    }

    /// `GET /platform/plans` (Q-106).
    pub async fn plans(&self) -> Result<Vec<Plan>, AppError> {
        Ok(self.registry.list_plans().await?)
    }

    /// `GET /platform/tenants`: terbaru dulu, berhalaman cursor (PRD 9).
    pub async fn list(
        &self,
        status: Option<&str>,
        cursor: Option<&str>,
        limit: Option<u32>,
    ) -> Result<Page<Tenant>, AppError> {
        let status = status
            .map(TenantStatus::parse)
            .transpose()
            .map_err(|_| fields("invalid", &["status"]))?;
        let (after, limit) = paging::<TenantCursor>(cursor, limit)?;
        let after = match after {
            None => None,
            Some(cursor) => Some(cursor.key().ok_or_else(|| fields("invalid", &["cursor"]))?),
        };
        let rows = self
            .registry
            .list_tenants(status, after, limit.saturating_add(1))
            .await?;
        Ok(Page::from_rows(rows, limit, TenantCursor::of))
    }

    async fn plan_exists(&self, id: PlanId) -> Result<bool, AppError> {
        Ok(self.plans().await?.iter().any(|plan| plan.id == id))
    }

    /// `POST /platform/tenants` (PLT-01, Q-102): tenant, subdomain bawaan, DEK, data awal tenant,
    /// dan admin pertama dengan password acak. Bila pengisian tenant gagal, tenant dan subdomainnya
    /// dihapus lagi dan jawabannya 500.
    pub async fn provision(
        &self,
        actor: PlatformActor,
        cmd: ProvisionCmd,
    ) -> Result<Provisioned, AppError> {
        let mut errors = Vec::new();
        let slug = validate(&cmd.slug, "slug", TenantSlug::parse, &mut errors);
        let npsn = validate(&cmd.npsn, "npsn", Npsn::parse, &mut errors);
        let name = validate(&cmd.name, "name", non_empty, &mut errors);
        let timezone = validate(
            &cmd.timezone,
            "timezone",
            TenantTimezone::parse,
            &mut errors,
        );
        let level = validate(
            &cmd.education_level,
            "education_level",
            EducationLevel::parse,
            &mut errors,
        );
        let plan = validate(&cmd.plan_id, "plan_id", plan_id, &mut errors);
        let admin_username = validate(
            &cmd.admin_username,
            "admin_username",
            non_empty,
            &mut errors,
        );
        if let Some(plan) = plan
            && !self.plan_exists(plan).await?
        {
            errors.push(FieldError {
                field: "plan_id".to_owned(),
                code: "invalid".to_owned(),
            });
        }
        let (
            Some(slug),
            Some(npsn),
            Some(name),
            Some(timezone),
            Some(level),
            Some(plan),
            Some(admin_username),
        ) = (slug, npsn, name, timezone, level, plan, admin_username)
        else {
            return Err(AppError::validation(errors));
        };
        if !errors.is_empty() {
            return Err(AppError::validation(errors));
        }

        let id = TenantId::from_uuid(Uuid::now_v7());
        let dek = self.keys.new_dek(id)?;
        let password = self.passwords.generate();
        let admin = FirstAdmin {
            id: UserId::from_uuid(Uuid::now_v7()),
            username: admin_username,
            password_hash: self.passwords.hash(password.clone()).await?,
        };
        let default_host = format!("{}.{}", slug.as_str(), self.base_domain);
        let tenant = self
            .registry
            .create_tenant(NewTenant {
                id,
                slug,
                npsn,
                name,
                timezone,
                education_level: level,
                plan_id: plan,
                organization_id: None,
                dek_wrapped: dek.bytes,
                dek_kek_version: dek.kek_version,
                default_host,
            })
            .await
            .map_err(|err| match err {
                RegistryError::Duplicate(UniqueField::Npsn) => fields("taken", &["npsn"]),
                // Subdomain bawaan diturunkan dari slug.
                RegistryError::Duplicate(UniqueField::Slug | UniqueField::Host) => {
                    fields("taken", &["slug"])
                }
                RegistryError::Internal(_) => AppError::internal(err),
            })?;

        if let Err(error) = self.provisioner.provision(id, &admin).await {
            tracing::error!(%error, tenant_id = %id, "pengisian tenant baru gagal; tenant dihapus");
            if let Err(error) = self.registry.delete_tenant(id).await {
                tracing::error!(%error, tenant_id = %id, "tenant yang gagal diisi tidak terhapus");
            }
            return Err(AppError::internal(error));
        }

        let mut audit = on_tenant(
            platform_audit(
                Some(actor.user),
                AuditAction::PlatformTenantCreate,
                actor.ip,
            ),
            id,
        );
        audit
            .details
            .insert("slug".to_owned(), json!(tenant.slug.as_str()));
        audit
            .details
            .insert("npsn".to_owned(), json!(tenant.npsn.as_str()));
        audit
            .details
            .insert("admin_username".to_owned(), json!(admin.username));
        // Tenant sudah jadi: audit yang gagal dicatat di log tanpa membatalkan jawaban 201.
        if let Err(error) = self.audit.record(&audit).await {
            tracing::error!(%error, tenant_id = %id, "audit pembuatan tenant gagal ditulis");
        }
        Ok(Provisioned {
            tenant,
            admin_username: admin.username,
            admin_password: password,
        })
    }

    /// `PATCH /platform/tenants/:id` (Q-104). Body kosong tidak mengubah apa pun. Setiap perubahan
    /// diaudit dan menghapus cache `host:{host}` semua host tenant itu.
    pub async fn update(
        &self,
        actor: PlatformActor,
        id: TenantId,
        cmd: UpdateTenantCmd,
    ) -> Result<Tenant, AppError> {
        let mut errors = Vec::new();
        let name = cmd
            .name
            .as_deref()
            .and_then(|value| validate(value, "name", non_empty, &mut errors));
        let timezone = cmd
            .timezone
            .as_deref()
            .and_then(|value| validate(value, "timezone", TenantTimezone::parse, &mut errors));
        let education_level = cmd.education_level.as_deref().and_then(|value| {
            validate(value, "education_level", EducationLevel::parse, &mut errors)
        });
        let plan = cmd
            .plan_id
            .as_deref()
            .and_then(|value| validate(value, "plan_id", plan_id, &mut errors));
        let status = cmd
            .status
            .as_deref()
            .and_then(|value| validate(value, "status", TenantStatus::parse, &mut errors));
        if let Some(plan) = plan
            && !self.plan_exists(plan).await?
        {
            errors.push(FieldError {
                field: "plan_id".to_owned(),
                code: "invalid".to_owned(),
            });
        }
        if !errors.is_empty() {
            return Err(AppError::validation(errors));
        }
        let changes = TenantChanges {
            name,
            timezone,
            education_level,
            plan_id: plan,
            status,
        };
        if changes.is_empty() {
            return self
                .registry
                .get_tenant(id)
                .await?
                .ok_or_else(|| AppError::not_found("tenant"));
        }

        let mut audit = on_tenant(
            platform_audit(
                Some(actor.user),
                AuditAction::PlatformTenantUpdate,
                actor.ip,
            ),
            id,
        );
        audit.details = change_details(&changes);
        match self.registry.update_tenant(id, &changes, &audit).await? {
            UpdateTenantOutcome::Updated { tenant, hosts } => {
                for host in &hosts {
                    self.cache.evict(host).await;
                }
                Ok(tenant)
            }
            UpdateTenantOutcome::NotFound => Err(AppError::not_found("tenant")),
            UpdateTenantOutcome::InvalidTransition { from, to } => Err(AppError::Conflict {
                code: ConflictCode::InvalidTransition,
                details: json!({ "from": from.as_str(), "to": to.as_str() }),
            }),
        }
    }
}

/// Nilai baru setiap kolom yang diubah, untuk `details` audit.
fn change_details(changes: &TenantChanges) -> serde_json::Map<String, Value> {
    let mut details = serde_json::Map::new();
    if let Some(name) = &changes.name {
        details.insert("name".to_owned(), json!(name));
    }
    if let Some(timezone) = changes.timezone {
        details.insert("timezone".to_owned(), json!(timezone.as_str()));
    }
    if let Some(level) = changes.education_level {
        details.insert("education_level".to_owned(), json!(level.as_str()));
    }
    if let Some(plan) = changes.plan_id {
        details.insert("plan_id".to_owned(), json!(plan.to_string()));
    }
    if let Some(status) = changes.status {
        details.insert("status".to_owned(), json!(status.as_str()));
    }
    details
}

/// Sesi impersonasi yang baru dimulai.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Impersonation {
    pub id: ImpersonationId,
    pub tenant: Tenant,
    pub ends_at: OffsetDateTime,
}

/// `POST /platform/tenants/:id/impersonate` (PLT-04, Q-101): alasan wajib, berakhir tepat
/// [`IMPERSONATION_DURATION`] kemudian, dan dicatat di audit platform dan audit tenant.
#[derive(Clone)]
pub struct Impersonate<R, U, A> {
    registry: R,
    users: U,
    tenant_audit: A,
}

impl<R: TenantRegistry, U: PlatformUserStore, A: AuditLog> Impersonate<R, U, A> {
    pub fn new(registry: R, users: U, tenant_audit: A) -> Self {
        Self {
            registry,
            users,
            tenant_audit,
        }
    }

    pub async fn execute(
        &self,
        actor: PlatformActor,
        tenant: TenantId,
        reason: &str,
    ) -> Result<Impersonation, AppError> {
        let reason = reason.trim();
        if reason.is_empty() {
            return Err(fields("required", &["reason"]));
        }
        let found = self
            .registry
            .get_tenant(tenant)
            .await?
            .ok_or_else(|| AppError::not_found("tenant"))?;
        let started_at = OffsetDateTime::now_utc();
        let session = NewImpersonation {
            id: ImpersonationId::from_uuid(Uuid::now_v7()),
            platform_user: actor.user,
            tenant,
            reason: reason.to_owned(),
            started_at,
            ends_at: started_at + IMPERSONATION_DURATION,
            ip: actor.ip,
        };
        let mut audit = on_tenant(
            platform_audit(Some(actor.user), AuditAction::PlatformImpersonate, actor.ip),
            tenant,
        );
        audit.impersonation_session_id = Some(session.id.as_uuid());
        audit.details.insert("reason".to_owned(), json!(reason));
        self.users.start_impersonation(&session, &audit).await?;

        let mut entry = AuditEntry::new(
            Actor::PlatformUser(actor.user),
            AuditAction::PlatformImpersonate,
            actor.ip,
        );
        entry.resource_type = Some("impersonation_session".to_owned());
        entry.resource_id = Some(session.id.to_string());
        entry.impersonation = Some(session.id);
        entry.details.insert("reason".to_owned(), json!(reason));
        self.tenant_audit
            .record(tenant, &entry)
            .await
            .map_err(AppError::internal)?;
        Ok(Impersonation {
            id: session.id,
            tenant: found,
            ends_at: session.ends_at,
        })
    }
}

/// Kelola pengguna platform lewat `ezcbt-migrator platform-user` (Q-103). Pelakunya sistem.
#[derive(Clone)]
pub struct PlatformUsers<U, W> {
    users: U,
    passwords: W,
}

fn user_outcome(outcome: ChangeUserOutcome) -> Result<ChangeUserOutcome, AppError> {
    match outcome {
        ChangeUserOutcome::Changed | ChangeUserOutcome::Unchanged => Ok(outcome),
        ChangeUserOutcome::NotFound => Err(AppError::not_found("user")),
        ChangeUserOutcome::Duplicate => Err(fields("taken", &["username"])),
        ChangeUserOutcome::MinSuperAdmins => {
            Err(violation(ConstraintCode::CardinalityMinActive, None))
        }
    }
}

fn user_audit(action: AuditAction, username: &str) -> PlatformAuditEntry {
    let mut audit = platform_audit(None, action, None);
    audit.resource_type = Some("platform_user".to_owned());
    audit.resource_id = Some(username.to_owned());
    audit
}

impl<U: PlatformUserStore, W: Passwords> PlatformUsers<U, W> {
    pub fn new(users: U, passwords: W) -> Self {
        Self { users, passwords }
    }

    pub async fn add(
        &self,
        username: &str,
        password: String,
        role: PlatformRole,
    ) -> Result<PlatformUserId, AppError> {
        let username = username.trim();
        let missing: Vec<&str> = [("username", username), ("password", password.as_str())]
            .into_iter()
            .filter(|(_, value)| value.is_empty())
            .map(|(field, _)| field)
            .collect();
        if !missing.is_empty() {
            return Err(fields("required", &missing));
        }
        if looks_like_password_hash(&password) {
            return Err(fields("invalid", &["password"]));
        }
        let id = PlatformUserId::from_uuid(Uuid::now_v7());
        let new = NewPlatformUser {
            id,
            username: username.to_owned(),
            password_hash: self.passwords.hash(password).await?,
            role,
        };
        let mut audit = user_audit(AuditAction::PlatformUserAdd, username);
        audit
            .details
            .insert("role".to_owned(), json!(role.as_str()));
        user_outcome(self.users.add_user(&new, &audit).await?)?;
        Ok(id)
    }

    pub async fn set_role(
        &self,
        username: &str,
        role: PlatformRole,
    ) -> Result<ChangeUserOutcome, AppError> {
        let mut audit = user_audit(AuditAction::PlatformUserSetRole, username);
        audit
            .details
            .insert("role".to_owned(), json!(role.as_str()));
        user_outcome(self.users.set_role(username, role, &audit).await?)
    }

    pub async fn deactivate(&self, username: &str) -> Result<ChangeUserOutcome, AppError> {
        let audit = user_audit(AuditAction::PlatformUserDeactivate, username);
        user_outcome(self.users.deactivate(username, &audit).await?)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use crate::ports::audit::AuditLogError;
    use crate::ports::platform::WrappedDek;
    use crate::tenancy::TenantCtx;

    use super::*;

    const PLAN: PlanId = PlanId::from_uuid(Uuid::from_u128(1));

    #[derive(Default)]
    struct Registry {
        created: Mutex<Vec<NewTenant>>,
        deleted: Mutex<Vec<TenantId>>,
        update: Mutex<Option<UpdateTenantOutcome>>,
        updates: Mutex<Vec<(TenantChanges, PlatformAuditEntry)>>,
    }

    fn tenant(new: &NewTenant) -> Tenant {
        Tenant {
            id: new.id,
            slug: new.slug.clone(),
            npsn: new.npsn.clone(),
            name: new.name.clone(),
            status: TenantStatus::Trial,
            timezone: new.timezone,
            education_level: new.education_level,
            plan_id: new.plan_id,
            organization_id: None,
            authz_epoch: 0,
            default_host: Some(new.default_host.clone()),
            created_at: OffsetDateTime::UNIX_EPOCH,
        }
    }

    impl TenantRegistry for &Registry {
        async fn create_tenant(&self, new: NewTenant) -> Result<Tenant, RegistryError> {
            let created = tenant(&new);
            self.created.lock().expect("kunci").push(new);
            Ok(created)
        }
        async fn get_tenant(&self, _: TenantId) -> Result<Option<Tenant>, RegistryError> {
            Ok(None)
        }
        async fn list_plans(&self) -> Result<Vec<Plan>, RegistryError> {
            Ok(vec![Plan {
                id: PLAN,
                code: "pro".to_owned(),
                name: "Pro".to_owned(),
                concurrent_participant_pct: None,
                storage_bytes: None,
                ai_platform_quota_monthly: None,
                custom_domain_allowed: true,
                dedicated_db_allowed: false,
            }])
        }
        async fn list_tenants(
            &self,
            _: Option<TenantStatus>,
            _: Option<TenantKey>,
            _: u32,
        ) -> Result<Vec<Tenant>, RegistryError> {
            Ok(Vec::new())
        }
        async fn update_tenant(
            &self,
            _: TenantId,
            changes: &TenantChanges,
            audit: &PlatformAuditEntry,
        ) -> Result<UpdateTenantOutcome, RegistryError> {
            self.updates
                .lock()
                .expect("kunci")
                .push((changes.clone(), audit.clone()));
            Ok(self
                .update
                .lock()
                .expect("kunci")
                .clone()
                .unwrap_or(UpdateTenantOutcome::NotFound))
        }
        async fn delete_tenant(&self, id: TenantId) -> Result<(), RegistryError> {
            self.deleted.lock().expect("kunci").push(id);
            Ok(())
        }
    }

    #[derive(Default)]
    struct Provisioner {
        fail: bool,
        admins: Mutex<Vec<FirstAdmin>>,
    }

    impl TenantProvisioner for &Provisioner {
        async fn provision(
            &self,
            _: TenantId,
            admin: &FirstAdmin,
        ) -> Result<(), PlatformPortError> {
            self.admins.lock().expect("kunci").push(admin.clone());
            if self.fail {
                return Err(PlatformPortError::new("gagal"));
            }
            Ok(())
        }
    }

    struct Keys;

    impl TenantKeys for Keys {
        fn new_dek(&self, _: TenantId) -> Result<WrappedDek, PlatformPortError> {
            Ok(WrappedDek {
                bytes: vec![1; 60],
                kek_version: 1,
            })
        }
    }

    struct Words;

    impl Passwords for Words {
        fn generate(&self) -> String {
            "Acak-Sintetis-20-Kar".to_owned()
        }
        async fn hash(&self, password: String) -> Result<String, PlatformPortError> {
            Ok(format!("$argon2id$uji${}", password.len()))
        }
    }

    #[derive(Default)]
    struct Cache(Mutex<Vec<String>>);

    impl TenantHostCache for &Cache {
        async fn get(&self, _: &str) -> Option<TenantCtx> {
            None
        }
        async fn put(&self, _: &str, _: &TenantCtx) {}
        async fn evict(&self, host: &str) {
            self.0.lock().expect("kunci").push(host.to_owned());
        }
    }

    #[derive(Default)]
    struct Audit(Mutex<Vec<PlatformAuditEntry>>);

    impl PlatformAuditLog for &Audit {
        async fn record(&self, entry: &PlatformAuditEntry) -> Result<(), AuditLogError> {
            self.0.lock().expect("kunci").push(entry.clone());
            Ok(())
        }
    }

    fn actor() -> PlatformActor {
        PlatformActor {
            user: PlatformUserId::from_uuid(Uuid::from_u128(7)),
            ip: None,
        }
    }

    fn cmd() -> ProvisionCmd {
        ProvisionCmd {
            slug: "sekolah-c".to_owned(),
            npsn: "T0000003".to_owned(),
            name: "SMK Contoh C".to_owned(),
            timezone: "Asia/Jayapura".to_owned(),
            education_level: "smk".to_owned(),
            plan_id: PLAN.to_string(),
            admin_username: "admin-c".to_owned(),
        }
    }

    #[tokio::test]
    async fn provisioning_mengembalikan_password_sekali_dan_mencatat_audit_tanpa_password() {
        let (registry, provisioner, cache, audit) = (
            Registry::default(),
            Provisioner::default(),
            Cache::default(),
            Audit::default(),
        );
        let tenants = PlatformTenants::new(
            &registry,
            &provisioner,
            Keys,
            Words,
            &cache,
            &audit,
            "goschool.id",
        );
        let done = tenants
            .provision(actor(), cmd())
            .await
            .expect("provisioning");
        assert_eq!(done.admin_password, "Acak-Sintetis-20-Kar");
        assert_eq!(done.admin_username, "admin-c");
        assert_eq!(
            done.tenant.default_host.as_deref(),
            Some("sekolah-c.goschool.id")
        );
        let created = registry.created.lock().expect("kunci");
        assert_eq!(created[0].dek_wrapped, vec![1; 60]);
        let admins = provisioner.admins.lock().expect("kunci");
        assert_eq!(admins[0].password_hash, "$argon2id$uji$20");
        let audits = audit.0.lock().expect("kunci");
        assert_eq!(audits.len(), 1);
        assert_eq!(audits[0].action, AuditAction::PlatformTenantCreate);
        assert!(
            !Value::Object(audits[0].details.clone())
                .to_string()
                .contains("Acak-Sintetis")
        );
    }

    #[tokio::test]
    async fn provisioning_gagal_menghapus_tenant_dan_menjawab_500() {
        let (registry, cache, audit) = (Registry::default(), Cache::default(), Audit::default());
        let provisioner = Provisioner {
            fail: true,
            ..Provisioner::default()
        };
        let tenants = PlatformTenants::new(
            &registry,
            &provisioner,
            Keys,
            Words,
            &cache,
            &audit,
            "goschool.id",
        );
        let error = tenants.provision(actor(), cmd()).await.expect_err("gagal");
        assert!(matches!(error, AppError::Internal(_)), "{error:?}");
        let id = registry.created.lock().expect("kunci")[0].id;
        assert_eq!(*registry.deleted.lock().expect("kunci"), [id]);
        assert!(audit.0.lock().expect("kunci").is_empty());
    }

    #[tokio::test]
    async fn provisioning_menolak_isian_tidak_sah_dan_paket_tidak_dikenal() {
        let (registry, provisioner, cache, audit) = (
            Registry::default(),
            Provisioner::default(),
            Cache::default(),
            Audit::default(),
        );
        let tenants = PlatformTenants::new(
            &registry,
            &provisioner,
            Keys,
            Words,
            &cache,
            &audit,
            "goschool.id",
        );
        let bad = ProvisionCmd {
            npsn: "t-1".to_owned(),
            admin_username: String::new(),
            plan_id: Uuid::from_u128(9).to_string(),
            ..cmd()
        };
        let Err(AppError::Validation { fields, .. }) = tenants.provision(actor(), bad).await else {
            panic!("harus validation_failed");
        };
        let fields: Vec<_> = fields
            .iter()
            .map(|field| (field.field.as_str(), field.code.as_str()))
            .collect();
        assert!(fields.contains(&("npsn", "invalid")), "{fields:?}");
        assert!(
            fields.contains(&("admin_username", "required")),
            "{fields:?}"
        );
        assert!(fields.contains(&("plan_id", "invalid")), "{fields:?}");
        assert!(registry.created.lock().expect("kunci").is_empty());
    }

    #[tokio::test]
    async fn ubah_tenant_mengosongkan_cache_dan_memetakan_transisi() {
        let (registry, provisioner, cache, audit) = (
            Registry::default(),
            Provisioner::default(),
            Cache::default(),
            Audit::default(),
        );
        let tenants = PlatformTenants::new(
            &registry,
            &provisioner,
            Keys,
            Words,
            &cache,
            &audit,
            "goschool.id",
        );
        let id = TenantId::from_uuid(Uuid::from_u128(3));
        let mut current = tenant(&NewTenant {
            id,
            slug: TenantSlug::parse("sekolah-c").expect("slug"),
            npsn: Npsn::parse("T0000003").expect("npsn"),
            name: "C".to_owned(),
            timezone: TenantTimezone::Wit,
            education_level: EducationLevel::Smk,
            plan_id: PLAN,
            organization_id: None,
            dek_wrapped: Vec::new(),
            dek_kek_version: 1,
            default_host: "sekolah-c.goschool.id".to_owned(),
        });
        current.status = TenantStatus::Suspended;
        *registry.update.lock().expect("kunci") = Some(UpdateTenantOutcome::Updated {
            tenant: current,
            hosts: vec![
                "sekolah-c.goschool.id".to_owned(),
                "cbt.contoh.sch.id".to_owned(),
            ],
        });
        let cmd = UpdateTenantCmd {
            status: Some("suspended".to_owned()),
            ..UpdateTenantCmd::default()
        };
        let updated = tenants
            .update(actor(), id, cmd.clone())
            .await
            .expect("ubah");
        assert_eq!(updated.status, TenantStatus::Suspended);
        assert_eq!(
            *cache.0.lock().expect("kunci"),
            ["sekolah-c.goschool.id", "cbt.contoh.sch.id"]
        );
        let (changes, entry) = registry.updates.lock().expect("kunci")[0].clone();
        assert_eq!(changes.status, Some(TenantStatus::Suspended));
        assert_eq!(entry.action, AuditAction::PlatformTenantUpdate);
        assert_eq!(entry.details["status"], "suspended");

        *registry.update.lock().expect("kunci") = Some(UpdateTenantOutcome::InvalidTransition {
            from: TenantStatus::Terminated,
            to: TenantStatus::Active,
        });
        let error = tenants
            .update(
                actor(),
                id,
                UpdateTenantCmd {
                    status: Some("active".to_owned()),
                    ..UpdateTenantCmd::default()
                },
            )
            .await
            .expect_err("final");
        let AppError::Conflict { code, details } = error else {
            panic!("harus 409");
        };
        assert_eq!(code, ConflictCode::InvalidTransition);
        assert_eq!(details, json!({ "from": "terminated", "to": "active" }));

        let error = tenants
            .update(
                actor(),
                id,
                UpdateTenantCmd {
                    status: Some("dibekukan".to_owned()),
                    ..UpdateTenantCmd::default()
                },
            )
            .await
            .expect_err("status tidak dikenal");
        assert!(matches!(error, AppError::Validation { .. }), "{error:?}");
    }
}
