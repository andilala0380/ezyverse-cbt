//! `classes` (PRD MST-04, Q-111) lewat [`TenantTx`].
//!
//! Kode tiba sudah dinormalisasi; keunikan per tenant dijaga indeks unik parsial
//! `classes_code_key`, sehingga pembuatan atau perubahan bersamaan dengan kode sama hanya berhasil
//! sekali tanpa kunci tambahan.

use application::ports::master::{
    Class, ClassPatch, ClassStore, CreateClassOutcome, DeleteClassOutcome, MasterPortError,
    NewClass, UpdateClassOutcome,
};
use domain::master::{ClassId, ClassMajor};
use domain::tenant::{EducationLevel, TenantId};
use sqlx::PgPool;
use time::OffsetDateTime;
use uuid::Uuid;

use super::port;
use crate::postgres::{PgTenantUnitOfWork, TenantTx};

struct ClassRow {
    id: Uuid,
    class_code: String,
    major: Option<String>,
    grade_level: i16,
    created_at: OffsetDateTime,
    updated_at: OffsetDateTime,
}

impl TryFrom<ClassRow> for Class {
    type Error = MasterPortError;

    fn try_from(row: ClassRow) -> Result<Self, Self::Error> {
        Ok(Self {
            id: ClassId::from_uuid(row.id),
            class_code: row.class_code,
            major: row.major,
            grade_level: u8::try_from(row.grade_level).map_err(port)?,
            created_at: row.created_at,
            updated_at: row.updated_at,
        })
    }
}

/// Kode dipakai kelas lain yang belum dihapus (migrasi 0013).
fn code_taken(err: &sqlx::Error) -> bool {
    err.as_database_error()
        .is_some_and(|db| db.is_unique_violation() && db.constraint() == Some("classes_code_key"))
}

#[derive(Clone)]
pub struct PgClasses {
    uow: PgTenantUnitOfWork,
}

impl PgClasses {
    pub fn new(pool: PgPool) -> Self {
        Self {
            uow: PgTenantUnitOfWork::new(pool),
        }
    }
}

/// Tingkat yang berlaku di tenant transaksi `tx` (PRD 4.6): `tenant_settings.grade_levels` atau
/// bawaan jenjangnya. Dipakai juga untuk tingkat paket soal (F1-05.1).
pub(crate) async fn tenant_grade_levels(
    tx: &mut TenantTx<'_>,
) -> Result<Vec<u8>, Box<dyn std::error::Error + Send + Sync>> {
    let tenant = tx.tenant_id();
    let row = sqlx::query!(
        "SELECT t.education_level, s.grade_levels AS \"grade_levels?\"
           FROM tenants t
           LEFT JOIN tenant_settings s ON s.tenant_id = t.id
          WHERE t.id = $1",
        tenant.as_uuid()
    )
    .fetch_one(tx.conn())
    .await?;
    let level = EducationLevel::parse(&row.education_level)?;
    let configured = row
        .grade_levels
        .map(|levels| {
            levels
                .into_iter()
                .map(u8::try_from)
                .collect::<Result<Vec<_>, _>>()
        })
        .transpose()?;
    Ok(level.grade_levels(configured.as_deref()))
}

impl ClassStore for PgClasses {
    async fn grade_levels(&self, tenant: TenantId) -> Result<Vec<u8>, MasterPortError> {
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        let levels = tenant_grade_levels(&mut tx).await.map_err(port)?;
        tx.commit().await.map_err(port)?;
        Ok(levels)
    }

    async fn list(&self, tenant: TenantId) -> Result<Vec<Class>, MasterPortError> {
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        let rows = sqlx::query_as!(
            ClassRow,
            r#"SELECT id, class_code, major, grade_level, created_at, updated_at
                 FROM classes
                WHERE tenant_id = $1 AND deleted_at IS NULL
                ORDER BY grade_level, class_code COLLATE "C""#,
            tenant.as_uuid()
        )
        .fetch_all(tx.conn())
        .await
        .map_err(port)?;
        tx.commit().await.map_err(port)?;
        rows.into_iter().map(Class::try_from).collect()
    }

    async fn create(
        &self,
        tenant: TenantId,
        class: &NewClass,
    ) -> Result<CreateClassOutcome, MasterPortError> {
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        let inserted = sqlx::query_as!(
            ClassRow,
            "INSERT INTO classes (tenant_id, id, class_code, major, grade_level)
             VALUES ($1, $2, $3, $4, $5)
             RETURNING id, class_code, major, grade_level, created_at, updated_at",
            tenant.as_uuid(),
            class.id.as_uuid(),
            class.code.as_str(),
            class.major.as_ref().map(ClassMajor::as_str),
            i16::from(class.grade_level)
        )
        .fetch_one(tx.conn())
        .await;
        match inserted {
            Ok(row) => {
                tx.commit().await.map_err(port)?;
                Ok(CreateClassOutcome::Created(row.try_into()?))
            }
            Err(err) if code_taken(&err) => Ok(CreateClassOutcome::CodeTaken),
            Err(err) => Err(port(err)),
        }
    }

    async fn update(
        &self,
        tenant: TenantId,
        id: ClassId,
        patch: &ClassPatch,
    ) -> Result<UpdateClassOutcome, MasterPortError> {
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        let updated = sqlx::query_as!(
            ClassRow,
            "UPDATE classes
                SET class_code = COALESCE($3, class_code),
                    major = CASE WHEN $4 THEN $5 ELSE major END,
                    grade_level = COALESCE($6, grade_level),
                    updated_at = now()
              WHERE tenant_id = $1 AND id = $2 AND deleted_at IS NULL
             RETURNING id, class_code, major, grade_level, created_at, updated_at",
            tenant.as_uuid(),
            id.as_uuid(),
            patch.code.as_ref().map(|code| code.as_str()),
            patch.major.is_some(),
            patch
                .major
                .as_ref()
                .and_then(|major| major.as_ref().map(ClassMajor::as_str)),
            patch.grade_level.map(i16::from)
        )
        .fetch_optional(tx.conn())
        .await;
        match updated {
            Ok(Some(row)) => {
                tx.commit().await.map_err(port)?;
                Ok(UpdateClassOutcome::Updated(row.try_into()?))
            }
            Ok(None) => Ok(UpdateClassOutcome::NotFound),
            Err(err) if code_taken(&err) => Ok(UpdateClassOutcome::CodeTaken),
            Err(err) => Err(port(err)),
        }
    }

    async fn delete(
        &self,
        tenant: TenantId,
        id: ClassId,
    ) -> Result<DeleteClassOutcome, MasterPortError> {
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        // Kunci baris lebih dulu: ujian yang sedang disimpan mengunci kelasnya `FOR SHARE`, sehingga
        // salah satu melihat hasil yang lain (Q-129).
        let locked = sqlx::query_scalar!(
            "SELECT id FROM classes
              WHERE tenant_id = $1 AND id = $2 AND deleted_at IS NULL
                FOR UPDATE",
            tenant.as_uuid(),
            id.as_uuid()
        )
        .fetch_optional(tx.conn())
        .await
        .map_err(port)?;
        if locked.is_none() {
            return Ok(DeleteClassOutcome::NotFound);
        }
        let in_use = sqlx::query_scalar!(
            r#"SELECT EXISTS (SELECT 1 FROM exam_classes c
                                JOIN exams e ON e.tenant_id = c.tenant_id AND e.id = c.exam_id
                               WHERE c.tenant_id = $1 AND c.class_id = $2
                                 AND e.deleted_at IS NULL)
               AS "in_use!""#,
            tenant.as_uuid(),
            id.as_uuid()
        )
        .fetch_one(tx.conn())
        .await
        .map_err(port)?;
        if in_use {
            return Ok(DeleteClassOutcome::InUse);
        }
        let deleted = sqlx::query!(
            "UPDATE classes SET deleted_at = now(), updated_at = now()
              WHERE tenant_id = $1 AND id = $2 AND deleted_at IS NULL",
            tenant.as_uuid(),
            id.as_uuid()
        )
        .execute(tx.conn())
        .await
        .map_err(port)?
        .rows_affected();
        tx.commit().await.map_err(port)?;
        Ok(if deleted == 0 {
            DeleteClassOutcome::NotFound
        } else {
            DeleteClassOutcome::Deleted
        })
    }
}
