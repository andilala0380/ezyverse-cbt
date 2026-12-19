//! `subjects` dan `exam_types` (PRD MST-09, Q-112) lewat [`TenantTx`](crate::postgres::TenantTx).
//!
//! Kedua tabel berbentuk sama; [`coded_store!`] menulis implementasi [`CodedStore`] per tabel agar
//! setiap kueri tetap diperiksa sqlx saat kompilasi. Kode tiba sudah dinormalisasi; keunikan per
//! tenant dijaga indeks unik parsial `<tabel>_code_key`, sehingga pembuatan atau perubahan bersamaan
//! dengan kode sama hanya berhasil sekali tanpa kunci tambahan.
//!
//! Hapus mengunci barisnya (`FOR UPDATE`) sebelum memeriksa paket soal yang memakainya (Q-125).
//! Pembuatan paket mengunci baris yang sama (`FOR SHARE`), sehingga yang berjalan belakangan selalu
//! melihat hasil yang lebih dulu: paket baru membuat hapus ditolak `InUse`, dan mapel yang baru
//! dihapus membuat pembuatan paket ditolak.

use application::ports::master::{
    CodedPatch, CodedRecord, CodedStore, CreateCodedOutcome, DeleteCodedOutcome, MasterPortError,
    NewCodedRecord, UpdateCodedOutcome,
};
use domain::master::{ExamType, MasterCode, MasterEntity, MasterName, Subject};
use domain::tenant::TenantId;
use sqlx::PgPool;
use time::OffsetDateTime;
use uuid::Uuid;

use super::port;
use crate::postgres::PgTenantUnitOfWork;

struct CodedRow {
    id: Uuid,
    code: String,
    name: String,
    created_at: OffsetDateTime,
    updated_at: OffsetDateTime,
}

fn record<E: MasterEntity>(row: CodedRow) -> CodedRecord<E> {
    CodedRecord {
        id: E::id_from_uuid(row.id),
        code: row.code,
        name: row.name,
        created_at: row.created_at,
        updated_at: row.updated_at,
    }
}

/// Kode dipakai data lain yang belum dihapus (migrasi 0014).
fn code_taken(err: &sqlx::Error, key: &str) -> bool {
    err.as_database_error()
        .is_some_and(|db| db.is_unique_violation() && db.constraint() == Some(key))
}

/// `$store` mengimplementasikan [`CodedStore<$entity>`] dengan kueri untuk satu tabel.
macro_rules! coded_store {
    (
        $(#[$doc:meta])*
        $store:ident, $entity:ty, key = $key:literal,
        list = $list:literal,
        insert = $insert:literal,
        update = $update:literal,
        lock = $lock:literal,
        in_use = $in_use:literal,
        delete = $delete:literal $(,)?
    ) => {
        $(#[$doc])*
        #[derive(Clone)]
        pub struct $store {
            uow: PgTenantUnitOfWork,
        }

        impl $store {
            pub fn new(pool: PgPool) -> Self {
                Self {
                    uow: PgTenantUnitOfWork::new(pool),
                }
            }
        }

        impl CodedStore<$entity> for $store {
            async fn list(
                &self,
                tenant: TenantId,
            ) -> Result<Vec<CodedRecord<$entity>>, MasterPortError> {
                let mut tx = self.uow.begin(tenant).await.map_err(port)?;
                let rows = sqlx::query_as!(CodedRow, $list, tenant.as_uuid())
                    .fetch_all(tx.conn())
                    .await
                    .map_err(port)?;
                tx.commit().await.map_err(port)?;
                Ok(rows.into_iter().map(record).collect())
            }

            async fn create(
                &self,
                tenant: TenantId,
                new: &NewCodedRecord<$entity>,
            ) -> Result<CreateCodedOutcome<$entity>, MasterPortError> {
                let mut tx = self.uow.begin(tenant).await.map_err(port)?;
                let inserted = sqlx::query_as!(
                    CodedRow,
                    $insert,
                    tenant.as_uuid(),
                    new.id.as_uuid(),
                    new.code.as_str(),
                    new.name.as_str()
                )
                .fetch_one(tx.conn())
                .await;
                match inserted {
                    Ok(row) => {
                        tx.commit().await.map_err(port)?;
                        Ok(CreateCodedOutcome::Created(record(row)))
                    }
                    Err(err) if code_taken(&err, $key) => Ok(CreateCodedOutcome::CodeTaken),
                    Err(err) => Err(port(err)),
                }
            }

            async fn update(
                &self,
                tenant: TenantId,
                id: <$entity as MasterEntity>::Id,
                patch: &CodedPatch,
            ) -> Result<UpdateCodedOutcome<$entity>, MasterPortError> {
                let mut tx = self.uow.begin(tenant).await.map_err(port)?;
                let updated = sqlx::query_as!(
                    CodedRow,
                    $update,
                    tenant.as_uuid(),
                    id.as_uuid(),
                    patch.code.as_ref().map(MasterCode::as_str),
                    patch.name.as_ref().map(MasterName::as_str)
                )
                .fetch_optional(tx.conn())
                .await;
                match updated {
                    Ok(Some(row)) => {
                        tx.commit().await.map_err(port)?;
                        Ok(UpdateCodedOutcome::Updated(record(row)))
                    }
                    Ok(None) => Ok(UpdateCodedOutcome::NotFound),
                    Err(err) if code_taken(&err, $key) => Ok(UpdateCodedOutcome::CodeTaken),
                    Err(err) => Err(port(err)),
                }
            }

            async fn delete(
                &self,
                tenant: TenantId,
                id: <$entity as MasterEntity>::Id,
            ) -> Result<DeleteCodedOutcome, MasterPortError> {
                let mut tx = self.uow.begin(tenant).await.map_err(port)?;
                let locked = sqlx::query_scalar!($lock, tenant.as_uuid(), id.as_uuid())
                    .fetch_optional(tx.conn())
                    .await
                    .map_err(port)?;
                if locked.is_none() {
                    return Ok(DeleteCodedOutcome::NotFound);
                }
                let in_use = sqlx::query_scalar!($in_use, tenant.as_uuid(), id.as_uuid())
                    .fetch_one(tx.conn())
                    .await
                    .map_err(port)?;
                if in_use {
                    return Ok(DeleteCodedOutcome::InUse);
                }
                sqlx::query!($delete, tenant.as_uuid(), id.as_uuid())
                    .execute(tx.conn())
                    .await
                    .map_err(port)?;
                tx.commit().await.map_err(port)?;
                Ok(DeleteCodedOutcome::Deleted)
            }
        }
    };
}

coded_store!(
    /// Mata pelajaran tenant.
    PgSubjects,
    Subject,
    key = "subjects_code_key",
    list = r#"SELECT id, code, name, created_at, updated_at
                FROM subjects
               WHERE tenant_id = $1 AND deleted_at IS NULL
               ORDER BY code COLLATE "C""#,
    insert = "INSERT INTO subjects (tenant_id, id, code, name)
              VALUES ($1, $2, $3, $4)
              RETURNING id, code, name, created_at, updated_at",
    update = "UPDATE subjects
                 SET code = COALESCE($3, code), name = COALESCE($4, name), updated_at = now()
               WHERE tenant_id = $1 AND id = $2 AND deleted_at IS NULL
              RETURNING id, code, name, created_at, updated_at",
    lock = "SELECT id FROM subjects
             WHERE tenant_id = $1 AND id = $2 AND deleted_at IS NULL
               FOR UPDATE",
    in_use = r#"SELECT EXISTS (SELECT 1 FROM question_packages
                                WHERE tenant_id = $1 AND subject_id = $2 AND deleted_at IS NULL)
                 AS "in_use!""#,
    delete = "UPDATE subjects SET deleted_at = now(), updated_at = now()
               WHERE tenant_id = $1 AND id = $2 AND deleted_at IS NULL",
);

coded_store!(
    /// Jenis ujian tenant.
    PgExamTypes,
    ExamType,
    key = "exam_types_code_key",
    list = r#"SELECT id, code, name, created_at, updated_at
                FROM exam_types
               WHERE tenant_id = $1 AND deleted_at IS NULL
               ORDER BY code COLLATE "C""#,
    insert = "INSERT INTO exam_types (tenant_id, id, code, name)
              VALUES ($1, $2, $3, $4)
              RETURNING id, code, name, created_at, updated_at",
    update = "UPDATE exam_types
                 SET code = COALESCE($3, code), name = COALESCE($4, name), updated_at = now()
               WHERE tenant_id = $1 AND id = $2 AND deleted_at IS NULL
              RETURNING id, code, name, created_at, updated_at",
    lock = "SELECT id FROM exam_types
             WHERE tenant_id = $1 AND id = $2 AND deleted_at IS NULL
               FOR UPDATE",
    in_use = r#"SELECT EXISTS (SELECT 1 FROM question_packages
                                WHERE tenant_id = $1 AND exam_type_id = $2 AND deleted_at IS NULL)
                 AS "in_use!""#,
    delete = "UPDATE exam_types SET deleted_at = now(), updated_at = now()
               WHERE tenant_id = $1 AND id = $2 AND deleted_at IS NULL",
);
