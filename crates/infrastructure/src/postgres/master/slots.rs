//! `exam_session_slots` dan `rooms` (PRD MST-06, Q-113) lewat [`TenantTx`](crate::postgres::TenantTx).
//!
//! Kedua tabel berbentuk sama; [`slot_store!`] menulis implementasi [`SlotStore`] per tabel agar
//! setiap kueri tetap diperiksa sqlx saat kompilasi. Keunikan nama per tenant tanpa membedakan
//! huruf besar/kecil dijaga indeks unik parsial `<tabel>_name_key` atas `lower(name)`, sehingga
//! pembuatan atau perubahan bersamaan dengan nama sama hanya berhasil sekali tanpa kunci tambahan.
//! Daftar diurutkan dengan collation `natural_sort` (migrasi 0015): "Sesi 2" sebelum "Sesi 10".
//! Sesi yang masih dijadwalkan di ujian belum terhapus tidak dapat dihapus (Q-129); ruang tidak
//! dirujuk tabel ujian.

use application::ports::master::{
    CreateSlotOutcome, DeleteSlotOutcome, MasterPortError, NewSlotRecord, SlotPatch, SlotRecord,
    SlotStore, UpdateSlotOutcome,
};
use domain::master::{MasterEntity, Room, SessionSlot, SlotCapacity, SlotName};
use domain::tenant::TenantId;
use sqlx::PgPool;
use time::OffsetDateTime;
use uuid::Uuid;

use super::port;
use crate::postgres::PgTenantUnitOfWork;

struct SlotRow {
    id: Uuid,
    name: String,
    capacity: Option<i32>,
    created_at: OffsetDateTime,
    updated_at: OffsetDateTime,
}

fn record<E: MasterEntity>(row: SlotRow) -> Result<SlotRecord<E>, MasterPortError> {
    let capacity = row
        .capacity
        .map(|value| SlotCapacity::new(i64::from(value)))
        .transpose()
        .map_err(port)?;
    Ok(SlotRecord {
        id: E::id_from_uuid(row.id),
        name: row.name,
        capacity,
        created_at: row.created_at,
        updated_at: row.updated_at,
    })
}

fn capacity(value: Option<SlotCapacity>) -> Option<i32> {
    value.map(|c| i32::from(c.get()))
}

/// Nama dipakai data lain yang belum dihapus (migrasi 0015).
fn name_taken(err: &sqlx::Error, key: &str) -> bool {
    err.as_database_error()
        .is_some_and(|db| db.is_unique_violation() && db.constraint() == Some(key))
}

/// `$store` mengimplementasikan [`SlotStore<$entity>`] dengan kueri untuk satu tabel.
macro_rules! slot_store {
    (
        $(#[$doc:meta])*
        $store:ident, $entity:ty, key = $key:literal,
        list = $list:literal,
        insert = $insert:literal,
        update = $update:literal,
        $(lock = $lock:literal, in_use = $in_use:literal,)?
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

        impl SlotStore<$entity> for $store {
            async fn list(
                &self,
                tenant: TenantId,
            ) -> Result<Vec<SlotRecord<$entity>>, MasterPortError> {
                let mut tx = self.uow.begin(tenant).await.map_err(port)?;
                let rows = sqlx::query_as!(SlotRow, $list, tenant.as_uuid())
                    .fetch_all(tx.conn())
                    .await
                    .map_err(port)?;
                tx.commit().await.map_err(port)?;
                rows.into_iter().map(record).collect()
            }

            async fn create(
                &self,
                tenant: TenantId,
                new: &NewSlotRecord<$entity>,
            ) -> Result<CreateSlotOutcome<$entity>, MasterPortError> {
                let mut tx = self.uow.begin(tenant).await.map_err(port)?;
                let inserted = sqlx::query_as!(
                    SlotRow,
                    $insert,
                    tenant.as_uuid(),
                    new.id.as_uuid(),
                    new.name.as_str(),
                    capacity(new.capacity)
                )
                .fetch_one(tx.conn())
                .await;
                match inserted {
                    Ok(row) => {
                        tx.commit().await.map_err(port)?;
                        Ok(CreateSlotOutcome::Created(record(row)?))
                    }
                    Err(err) if name_taken(&err, $key) => Ok(CreateSlotOutcome::NameTaken),
                    Err(err) => Err(port(err)),
                }
            }

            async fn update(
                &self,
                tenant: TenantId,
                id: <$entity as MasterEntity>::Id,
                patch: &SlotPatch,
            ) -> Result<UpdateSlotOutcome<$entity>, MasterPortError> {
                let mut tx = self.uow.begin(tenant).await.map_err(port)?;
                let updated = sqlx::query_as!(
                    SlotRow,
                    $update,
                    tenant.as_uuid(),
                    id.as_uuid(),
                    patch.name.as_ref().map(SlotName::as_str),
                    patch.capacity.is_some(),
                    capacity(patch.capacity.flatten())
                )
                .fetch_optional(tx.conn())
                .await;
                match updated {
                    Ok(Some(row)) => {
                        tx.commit().await.map_err(port)?;
                        Ok(UpdateSlotOutcome::Updated(record(row)?))
                    }
                    Ok(None) => Ok(UpdateSlotOutcome::NotFound),
                    Err(err) if name_taken(&err, $key) => Ok(UpdateSlotOutcome::NameTaken),
                    Err(err) => Err(port(err)),
                }
            }

            async fn delete(
                &self,
                tenant: TenantId,
                id: <$entity as MasterEntity>::Id,
            ) -> Result<DeleteSlotOutcome, MasterPortError> {
                let mut tx = self.uow.begin(tenant).await.map_err(port)?;
                $(
                    // Kunci baris lebih dulu: ujian yang sedang disimpan mengunci sesinya
                    // `FOR SHARE`, sehingga salah satu melihat hasil yang lain (Q-129).
                    let locked = sqlx::query_scalar!($lock, tenant.as_uuid(), id.as_uuid())
                        .fetch_optional(tx.conn())
                        .await
                        .map_err(port)?;
                    if locked.is_none() {
                        return Ok(DeleteSlotOutcome::NotFound);
                    }
                    let in_use = sqlx::query_scalar!($in_use, tenant.as_uuid(), id.as_uuid())
                        .fetch_one(tx.conn())
                        .await
                        .map_err(port)?;
                    if in_use {
                        return Ok(DeleteSlotOutcome::InUse);
                    }
                )?
                let deleted = sqlx::query!($delete, tenant.as_uuid(), id.as_uuid())
                    .execute(tx.conn())
                    .await
                    .map_err(port)?
                    .rows_affected();
                tx.commit().await.map_err(port)?;
                Ok(if deleted == 0 {
                    DeleteSlotOutcome::NotFound
                } else {
                    DeleteSlotOutcome::Deleted
                })
            }
        }
    };
}

slot_store!(
    /// Sesi ujian tenant.
    PgSessionSlots,
    SessionSlot,
    key = "exam_session_slots_name_key",
    list = "SELECT id, name, capacity, created_at, updated_at
              FROM exam_session_slots
             WHERE tenant_id = $1 AND deleted_at IS NULL
             ORDER BY name COLLATE natural_sort",
    insert = "INSERT INTO exam_session_slots (tenant_id, id, name, capacity)
              VALUES ($1, $2, $3, $4)
              RETURNING id, name, capacity, created_at, updated_at",
    update = "UPDATE exam_session_slots
                 SET name = COALESCE($3, name),
                     capacity = CASE WHEN $4 THEN $5 ELSE capacity END,
                     updated_at = now()
               WHERE tenant_id = $1 AND id = $2 AND deleted_at IS NULL
              RETURNING id, name, capacity, created_at, updated_at",
    lock = "SELECT id FROM exam_session_slots
             WHERE tenant_id = $1 AND id = $2 AND deleted_at IS NULL
               FOR UPDATE",
    in_use = r#"SELECT EXISTS (SELECT 1 FROM exam_session_windows w
                                 JOIN exams e ON e.tenant_id = w.tenant_id AND e.id = w.exam_id
                                WHERE w.tenant_id = $1 AND w.session_slot_id = $2
                                  AND e.deleted_at IS NULL)
                AS "in_use!""#,
    delete = "UPDATE exam_session_slots SET deleted_at = now(), updated_at = now()
               WHERE tenant_id = $1 AND id = $2 AND deleted_at IS NULL",
);

slot_store!(
    /// Ruang ujian tenant.
    PgRooms,
    Room,
    key = "rooms_name_key",
    list = "SELECT id, name, capacity, created_at, updated_at
              FROM rooms
             WHERE tenant_id = $1 AND deleted_at IS NULL
             ORDER BY name COLLATE natural_sort",
    insert = "INSERT INTO rooms (tenant_id, id, name, capacity)
              VALUES ($1, $2, $3, $4)
              RETURNING id, name, capacity, created_at, updated_at",
    update = "UPDATE rooms
                 SET name = COALESCE($3, name),
                     capacity = CASE WHEN $4 THEN $5 ELSE capacity END,
                     updated_at = now()
               WHERE tenant_id = $1 AND id = $2 AND deleted_at IS NULL
              RETURNING id, name, capacity, created_at, updated_at",
    delete = "UPDATE rooms SET deleted_at = now(), updated_at = now()
               WHERE tenant_id = $1 AND id = $2 AND deleted_at IS NULL",
);
