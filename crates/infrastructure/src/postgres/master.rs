//! `academic_years` (PRD MST-07, Q-110) lewat [`TenantTx`]. Kelas di [`classes`]; mata pelajaran dan
//! jenis ujian di [`coded`]; sesi dan ruang ujian di [`slots`].
//!
//! Pembuatan, perubahan, dan penghapusan per tenant diserialkan dengan advisory lock transaksi,
//! sehingga "tahun pertama otomatis aktif" dan aktivasi tidak berpacu. Indeks unik parsial
//! `academic_years_active_key` tetap menjadi pagar terakhir: tidak mungkin ada dua tahun aktif.

use application::ports::master::{
    AcademicYear, AcademicYearPatch, AcademicYearStore, CreateYearOutcome, DeleteYearOutcome,
    MasterPortError, NewAcademicYear, UpdateYearOutcome,
};
use domain::master::AcademicYearId;
use domain::tenant::TenantId;
use sqlx::PgPool;
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use super::{PgTenantUnitOfWork, TenantTx};

pub mod classes;
pub mod coded;
pub mod slots;

pub use classes::PgClasses;
pub use coded::{PgExamTypes, PgSubjects};
pub use slots::{PgRooms, PgSessionSlots};

struct YearRow {
    id: Uuid,
    name: String,
    start_date: Date,
    end_date: Date,
    is_active: bool,
    created_at: OffsetDateTime,
    updated_at: OffsetDateTime,
}

impl From<YearRow> for AcademicYear {
    fn from(row: YearRow) -> Self {
        Self {
            id: AcademicYearId::from_uuid(row.id),
            name: row.name,
            start_date: row.start_date,
            end_date: row.end_date,
            is_active: row.is_active,
            created_at: row.created_at,
            updated_at: row.updated_at,
        }
    }
}

/// Pelanggaran yang berasal dari masukan, dikenali lewat nama constraint di migrasi 0012.
enum Rejected {
    NameTaken,
    InvalidPeriod,
}

fn rejected(err: &sqlx::Error) -> Option<Rejected> {
    let db = err.as_database_error()?;
    match db.constraint()? {
        "academic_years_name_key" if db.is_unique_violation() => Some(Rejected::NameTaken),
        "academic_years_period_check" if db.is_check_violation() => Some(Rejected::InvalidPeriod),
        _ => None,
    }
}

fn port(err: impl Into<Box<dyn std::error::Error + Send + Sync>>) -> MasterPortError {
    MasterPortError::new(err)
}

#[derive(Clone)]
pub struct PgAcademicYears {
    uow: PgTenantUnitOfWork,
}

impl PgAcademicYears {
    pub fn new(pool: PgPool) -> Self {
        Self {
            uow: PgTenantUnitOfWork::new(pool),
        }
    }

    async fn begin_locked(&self, tenant: TenantId) -> Result<TenantTx<'static>, MasterPortError> {
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        let key = format!("academic_years:{tenant}");
        sqlx::query!(
            r#"SELECT 1 AS "locked!" FROM pg_advisory_xact_lock(hashtextextended($1, 0))"#,
            key
        )
        .fetch_one(tx.conn())
        .await
        .map_err(port)?;
        Ok(tx)
    }
}

async fn find(tx: &mut TenantTx<'_>, id: Uuid) -> Result<Option<AcademicYear>, sqlx::Error> {
    let tenant = tx.tenant_id().as_uuid();
    let row = sqlx::query_as!(
        YearRow,
        "SELECT id, name, start_date, end_date, is_active, created_at, updated_at
           FROM academic_years
          WHERE tenant_id = $1 AND id = $2 AND deleted_at IS NULL",
        tenant,
        id
    )
    .fetch_optional(tx.conn())
    .await?;
    Ok(row.map(Into::into))
}

impl AcademicYearStore for PgAcademicYears {
    async fn list(&self, tenant: TenantId) -> Result<Vec<AcademicYear>, MasterPortError> {
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        let rows = sqlx::query_as!(
            YearRow,
            "SELECT id, name, start_date, end_date, is_active, created_at, updated_at
               FROM academic_years
              WHERE tenant_id = $1 AND deleted_at IS NULL
              ORDER BY name DESC",
            tenant.as_uuid()
        )
        .fetch_all(tx.conn())
        .await
        .map_err(port)?;
        tx.commit().await.map_err(port)?;
        Ok(rows.into_iter().map(Into::into).collect())
    }

    async fn create(
        &self,
        tenant: TenantId,
        year: &NewAcademicYear,
    ) -> Result<CreateYearOutcome, MasterPortError> {
        let mut tx = self.begin_locked(tenant).await?;
        let inserted = sqlx::query_as!(
            YearRow,
            "INSERT INTO academic_years (tenant_id, id, name, start_date, end_date, is_active)
             SELECT $1, $2, $3, $4, $5,
                    NOT EXISTS (SELECT 1 FROM academic_years
                                 WHERE tenant_id = $1 AND is_active AND deleted_at IS NULL)
             RETURNING id, name, start_date, end_date, is_active, created_at, updated_at",
            tenant.as_uuid(),
            year.id.as_uuid(),
            year.name.as_str(),
            year.period.start(),
            year.period.end()
        )
        .fetch_one(tx.conn())
        .await;
        match inserted {
            Ok(row) => {
                tx.commit().await.map_err(port)?;
                Ok(CreateYearOutcome::Created(row.into()))
            }
            Err(err) => match rejected(&err) {
                Some(Rejected::NameTaken) => Ok(CreateYearOutcome::NameTaken),
                _ => Err(port(err)),
            },
        }
    }

    async fn update(
        &self,
        tenant: TenantId,
        id: AcademicYearId,
        patch: &AcademicYearPatch,
    ) -> Result<UpdateYearOutcome, MasterPortError> {
        let mut tx = self.begin_locked(tenant).await?;
        if find(&mut tx, id.as_uuid()).await.map_err(port)?.is_none() {
            return Ok(UpdateYearOutcome::NotFound);
        }
        if patch.activate {
            sqlx::query!(
                "UPDATE academic_years SET is_active = false, updated_at = now()
                  WHERE tenant_id = $1 AND is_active AND id <> $2",
                tenant.as_uuid(),
                id.as_uuid()
            )
            .execute(tx.conn())
            .await
            .map_err(port)?;
        }
        let updated = sqlx::query_as!(
            YearRow,
            "UPDATE academic_years
                SET name = COALESCE($3, name),
                    start_date = COALESCE($4, start_date),
                    end_date = COALESCE($5, end_date),
                    is_active = is_active OR $6,
                    updated_at = now()
              WHERE tenant_id = $1 AND id = $2 AND deleted_at IS NULL
             RETURNING id, name, start_date, end_date, is_active, created_at, updated_at",
            tenant.as_uuid(),
            id.as_uuid(),
            patch.name.as_ref().map(|name| name.as_str()),
            patch.start_date,
            patch.end_date,
            patch.activate
        )
        .fetch_one(tx.conn())
        .await;
        match updated {
            Ok(row) => {
                tx.commit().await.map_err(port)?;
                Ok(UpdateYearOutcome::Updated(row.into()))
            }
            Err(err) => match rejected(&err) {
                Some(Rejected::NameTaken) => Ok(UpdateYearOutcome::NameTaken),
                Some(Rejected::InvalidPeriod) => Ok(UpdateYearOutcome::InvalidPeriod),
                None => Err(port(err)),
            },
        }
    }

    async fn delete(
        &self,
        tenant: TenantId,
        id: AcademicYearId,
    ) -> Result<DeleteYearOutcome, MasterPortError> {
        let mut tx = self.begin_locked(tenant).await?;
        let Some(year) = find(&mut tx, id.as_uuid()).await.map_err(port)? else {
            return Ok(DeleteYearOutcome::NotFound);
        };
        if year.is_active {
            return Ok(DeleteYearOutcome::Active);
        }
        sqlx::query!(
            "UPDATE academic_years SET deleted_at = now(), updated_at = now()
              WHERE tenant_id = $1 AND id = $2 AND deleted_at IS NULL",
            tenant.as_uuid(),
            id.as_uuid()
        )
        .execute(tx.conn())
        .await
        .map_err(port)?;
        tx.commit().await.map_err(port)?;
        Ok(DeleteYearOutcome::Deleted)
    }
}
