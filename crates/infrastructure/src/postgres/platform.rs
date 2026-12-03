//! Registri tenant lewat role `ezcbt_platform` (BE §5.5).

use application::ports::platform::{
    NewTenant, Plan, RegistryError, Tenant, TenantRegistry, UniqueField,
};
use domain::tenant::{
    EducationLevel, Npsn, OrganizationId, PlanId, TenantError, TenantId, TenantSlug, TenantStatus,
    TenantTimezone,
};
use sqlx::PgPool;

/// Implementasi [`TenantRegistry`]. Pool harus terhubung sebagai `ezcbt_platform`.
#[derive(Clone)]
pub struct PgTenantRegistry {
    pool: PgPool,
}

impl PgTenantRegistry {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

fn internal(err: impl std::error::Error + Send + Sync + 'static) -> RegistryError {
    RegistryError::Internal(Box::new(err))
}

/// Pelanggaran unik dipetakan lewat nama constraint di migrasi 0002.
fn map_insert_error(err: sqlx::Error) -> RegistryError {
    let field = err
        .as_database_error()
        .filter(|e| e.is_unique_violation())
        .and_then(|e| match e.constraint()? {
            "tenants_npsn_key" => Some(UniqueField::Npsn),
            "tenants_slug_key" => Some(UniqueField::Slug),
            "tenant_domains_pkey" => Some(UniqueField::Host),
            _ => None,
        });
    match field {
        Some(field) => RegistryError::Duplicate(field),
        None => internal(err),
    }
}

struct TenantRow {
    id: uuid::Uuid,
    slug: String,
    npsn: String,
    name: String,
    status: String,
    timezone: String,
    education_level: String,
    plan_id: uuid::Uuid,
    organization_id: Option<uuid::Uuid>,
    authz_epoch: i64,
}

impl TryFrom<TenantRow> for Tenant {
    type Error = TenantError;

    fn try_from(row: TenantRow) -> Result<Self, Self::Error> {
        Ok(Tenant {
            id: TenantId::from_uuid(row.id),
            slug: TenantSlug::parse(&row.slug)?,
            npsn: Npsn::parse(&row.npsn)?,
            name: row.name,
            status: TenantStatus::parse(&row.status)?,
            timezone: TenantTimezone::parse(&row.timezone)?,
            education_level: EducationLevel::parse(&row.education_level)?,
            plan_id: PlanId::from_uuid(row.plan_id),
            organization_id: row.organization_id.map(OrganizationId::from_uuid),
            authz_epoch: row.authz_epoch,
        })
    }
}

impl TenantRegistry for PgTenantRegistry {
    async fn create_tenant(&self, new: NewTenant) -> Result<Tenant, RegistryError> {
        let mut tx = self.pool.begin().await.map_err(internal)?;
        let row = sqlx::query_as!(
            TenantRow,
            r#"INSERT INTO tenants (id, slug, npsn, name, timezone, education_level, plan_id,
                                   organization_id, dek_wrapped, dek_kek_version)
               VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)
               RETURNING id, slug, npsn, name, status, timezone, education_level, plan_id,
                         organization_id, authz_epoch"#,
            new.id.as_uuid(),
            new.slug.as_str(),
            new.npsn.as_str(),
            new.name,
            new.timezone.as_str(),
            new.education_level.as_str(),
            new.plan_id.as_uuid(),
            new.organization_id.map(|o| o.as_uuid()),
            new.dek_wrapped,
            new.dek_kek_version,
        )
        .fetch_one(&mut *tx)
        .await
        .map_err(map_insert_error)?;

        sqlx::query!(
            "INSERT INTO tenant_domains (host, tenant_id, kind) VALUES ($1, $2, 'subdomain')",
            new.default_host,
            new.id.as_uuid(),
        )
        .execute(&mut *tx)
        .await
        .map_err(map_insert_error)?;

        tx.commit().await.map_err(internal)?;
        Tenant::try_from(row).map_err(internal)
    }

    async fn get_tenant(&self, id: TenantId) -> Result<Option<Tenant>, RegistryError> {
        let row = sqlx::query_as!(
            TenantRow,
            "SELECT id, slug, npsn, name, status, timezone, education_level, plan_id,
                    organization_id, authz_epoch
             FROM tenants WHERE id = $1",
            id.as_uuid(),
        )
        .fetch_optional(&self.pool)
        .await
        .map_err(internal)?;
        row.map(Tenant::try_from).transpose().map_err(internal)
    }

    async fn list_plans(&self) -> Result<Vec<Plan>, RegistryError> {
        let rows = sqlx::query!(
            "SELECT id, code, name, concurrent_participant_pct, storage_bytes,
                    ai_platform_quota_monthly, custom_domain_allowed, dedicated_db_allowed
             FROM plans ORDER BY code",
        )
        .fetch_all(&self.pool)
        .await
        .map_err(internal)?;
        Ok(rows
            .into_iter()
            .map(|r| Plan {
                id: PlanId::from_uuid(r.id),
                code: r.code,
                name: r.name,
                concurrent_participant_pct: r.concurrent_participant_pct,
                storage_bytes: r.storage_bytes,
                ai_platform_quota_monthly: r.ai_platform_quota_monthly,
                custom_domain_allowed: r.custom_domain_allowed,
                dedicated_db_allowed: r.dedicated_db_allowed,
            })
            .collect())
    }
}
