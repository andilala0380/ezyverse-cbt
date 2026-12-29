//! `question_packages`, `question_package_counters`, `question_package_shares` (PRD QB-01, QB-02,
//! QB-15; Q-125 opsi a) lewat [`TenantTx`].
//!
//! Pembuatan paket dalam satu transaksi: kunci baris mapel dan jenis ujian (`FOR SHARE`, lihat
//! [`super::master::coded`]), ambil NNN berikutnya dari penghitung awalannya (`INSERT ... ON
//! CONFLICT DO UPDATE ... RETURNING` mengunci baris penghitung sampai commit, sehingga pembuatan
//! bersamaan dengan awalan sama mendapat nomor berurutan), sisipkan paket, salin soal paket sumber
//! bila paket adalah salinan (Q-126), lalu tulis auditnya.

use std::collections::HashMap;

use application::ports::audit::AuditEntry;
use application::ports::question_packages::{
    CreatePackageOutcome, NewPackage, PackageDeleted, PackageQuery, PackageShare, QuestionPackage,
    QuestionPackagePortError, QuestionPackageStore, RecipientQuery, ShareRecipient,
};
use domain::identity::UserId;
use domain::master::{ExamTypeId, SubjectId};
use domain::question_bank::{
    PackageName, QuestionPackageId, ShareMode, package_code, package_code_prefix,
};
use domain::tenant::TenantId;
use serde_json::json;
use sqlx::PgPool;
use time::OffsetDateTime;
use uuid::Uuid;

use super::audit::insert_audit_entry;
use super::master::classes::tenant_grade_levels;
use super::questions::copy_contents;
use super::students::contains_pattern;
use super::{PgTenantUnitOfWork, TenantTx};

fn port(err: impl Into<Box<dyn std::error::Error + Send + Sync>>) -> QuestionPackagePortError {
    QuestionPackagePortError::new(err)
}

struct PackageRow {
    id: Uuid,
    code: String,
    name: String,
    subject_id: Uuid,
    grade_level: i16,
    exam_type_id: Uuid,
    owner_id: Uuid,
    owner_username: String,
    owner_name: Option<String>,
    locked: bool,
    created_at: OffsetDateTime,
    updated_at: OffsetDateTime,
}

struct ShareRow {
    package_id: Uuid,
    user_id: Uuid,
    mode: String,
}

/// Paket dari barisnya beserta daftar berbagi `shares` (urut ID pengguna).
fn package(
    row: PackageRow,
    shares: Vec<PackageShare>,
) -> Result<QuestionPackage, QuestionPackagePortError> {
    Ok(QuestionPackage {
        id: QuestionPackageId::from_uuid(row.id),
        code: row.code,
        name: row.name,
        subject_id: SubjectId::from_uuid(row.subject_id),
        grade_level: u8::try_from(row.grade_level).map_err(port)?,
        exam_type_id: ExamTypeId::from_uuid(row.exam_type_id),
        owner_id: UserId::from_uuid(row.owner_id),
        owner_username: row.owner_username,
        owner_name: row.owner_name,
        shares,
        locked: row.locked,
        created_at: row.created_at,
        updated_at: row.updated_at,
    })
}

/// Melengkapi `rows` dengan daftar berbaginya, dengan urutan baris tetap.
async fn with_shares(
    tx: &mut TenantTx<'_>,
    rows: Vec<PackageRow>,
) -> Result<Vec<QuestionPackage>, QuestionPackagePortError> {
    if rows.is_empty() {
        return Ok(Vec::new());
    }
    let ids: Vec<Uuid> = rows.iter().map(|row| row.id).collect();
    let share_rows = sqlx::query_as!(
        ShareRow,
        "SELECT package_id, user_id, mode
           FROM question_package_shares
          WHERE tenant_id = $1 AND package_id = ANY($2)
          ORDER BY package_id, user_id",
        tx.tenant_id().as_uuid(),
        &ids
    )
    .fetch_all(tx.conn())
    .await
    .map_err(port)?;
    let mut shares: HashMap<Uuid, Vec<PackageShare>> = HashMap::new();
    for row in share_rows {
        shares
            .entry(row.package_id)
            .or_default()
            .push(PackageShare {
                user_id: UserId::from_uuid(row.user_id),
                mode: ShareMode::parse(&row.mode).map_err(port)?,
            });
    }
    rows.into_iter()
        .map(|row| {
            let list = shares.remove(&row.id).unwrap_or_default();
            package(row, list)
        })
        .collect()
}

async fn fetch_package(
    tx: &mut TenantTx<'_>,
    id: QuestionPackageId,
) -> Result<Option<QuestionPackage>, QuestionPackagePortError> {
    let row = sqlx::query_as!(
        PackageRow,
        r#"SELECT p.id, p.code, p.name, p.subject_id, p.grade_level, p.exam_type_id, p.owner_id,
                  u.username AS owner_username,
                  -- Subkueri, bukan LEFT JOIN: nullability kolom LEFT JOIN ditebak sqlx dari
                  -- rencana kueri, yang berbeda antar-basis data.
                  (SELECT sp.name FROM staff_profiles sp
                    WHERE sp.tenant_id = p.tenant_id AND sp.user_id = p.owner_id) AS "owner_name?",
                  question_package_locked(p.tenant_id, p.id) AS "locked!",
                  p.created_at, p.updated_at
             FROM question_packages p
             JOIN users u ON u.tenant_id = p.tenant_id AND u.id = p.owner_id
            WHERE p.tenant_id = $1 AND p.id = $2 AND p.deleted_at IS NULL"#,
        tx.tenant_id().as_uuid(),
        id.as_uuid()
    )
    .fetch_optional(tx.conn())
    .await
    .map_err(port)?;
    Ok(with_shares(tx, row.into_iter().collect()).await?.pop())
}

/// Hasil [`guard_package`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PackageGuard {
    /// Paket tidak ada atau sudah dihapus.
    Missing,
    /// Sudah dikerjakan peserta (QB-12, Q-135).
    Locked,
    /// Boleh diubah isinya; baris paket terkunci `FOR UPDATE` sampai transaksi selesai.
    Open,
}

/// Mengunci baris paket `FOR UPDATE` lalu memeriksa kunci QB-12, sebelum soal atau wacananya
/// diubah. Mulai ujian mengunci baris yang sama `FOR SHARE` sebelum mengisi `started_at`,
/// sehingga keduanya berurutan.
///
/// Pemeriksaan sengaja pernyataan terpisah: di READ COMMITTED, subquery dalam pernyataan yang
/// menunggu kunci baris memakai snapshot dari sebelum menunggu dan tidak melihat `started_at`
/// yang baru di-commit; pernyataan berikutnya memakai snapshot baru.
pub(crate) async fn guard_package(
    tx: &mut TenantTx<'_>,
    package: QuestionPackageId,
) -> Result<PackageGuard, sqlx::Error> {
    let found = sqlx::query_scalar!(
        "SELECT id FROM question_packages
          WHERE tenant_id = $1 AND id = $2 AND deleted_at IS NULL
            FOR UPDATE",
        tx.tenant_id().as_uuid(),
        package.as_uuid()
    )
    .fetch_optional(tx.conn())
    .await?;
    if found.is_none() {
        return Ok(PackageGuard::Missing);
    }
    let locked = sqlx::query_scalar!(
        r#"SELECT question_package_locked($1, $2) AS "locked!""#,
        tx.tenant_id().as_uuid(),
        package.as_uuid()
    )
    .fetch_one(tx.conn())
    .await?;
    Ok(if locked {
        PackageGuard::Locked
    } else {
        PackageGuard::Open
    })
}

#[derive(Clone)]
pub struct PgQuestionPackages {
    uow: PgTenantUnitOfWork,
}

impl PgQuestionPackages {
    pub fn new(pool: PgPool) -> Self {
        Self {
            uow: PgTenantUnitOfWork::new(pool),
        }
    }
}

impl QuestionPackageStore for PgQuestionPackages {
    async fn grade_levels(&self, tenant: TenantId) -> Result<Vec<u8>, QuestionPackagePortError> {
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        let levels = tenant_grade_levels(&mut tx).await.map_err(port)?;
        tx.commit().await.map_err(port)?;
        Ok(levels)
    }

    async fn list(
        &self,
        tenant: TenantId,
        query: &PackageQuery,
    ) -> Result<Vec<QuestionPackage>, QuestionPackagePortError> {
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        let rows = sqlx::query_as!(
            PackageRow,
            r#"SELECT p.id, p.code, p.name, p.subject_id, p.grade_level, p.exam_type_id,
                      p.owner_id, u.username AS owner_username,
                      (SELECT sp.name FROM staff_profiles sp
                        WHERE sp.tenant_id = p.tenant_id AND sp.user_id = p.owner_id)
                        AS "owner_name?",
                      question_package_locked(p.tenant_id, p.id) AS "locked!",
                      p.created_at, p.updated_at
                 FROM question_packages p
                 JOIN users u ON u.tenant_id = p.tenant_id AND u.id = p.owner_id
                WHERE p.tenant_id = $1 AND p.deleted_at IS NULL
                  AND ($2::uuid IS NULL OR p.owner_id = $2
                       OR EXISTS (SELECT 1 FROM question_package_shares s
                                   WHERE s.tenant_id = p.tenant_id AND s.package_id = p.id
                                     AND s.user_id = $2))
                  AND ($3::text IS NULL OR p.code ILIKE $3 OR p.name ILIKE $3)
                  AND ($4::text IS NULL OR p.code COLLATE "C" > $4)
                ORDER BY p.code COLLATE "C"
                LIMIT $5"#,
            tenant.as_uuid(),
            query.viewer.map(|user| user.as_uuid()),
            query.search.as_deref().map(contains_pattern),
            query.after.as_deref(),
            i64::from(query.fetch)
        )
        .fetch_all(tx.conn())
        .await
        .map_err(port)?;
        let packages = with_shares(&mut tx, rows).await?;
        tx.commit().await.map_err(port)?;
        Ok(packages)
    }

    async fn find(
        &self,
        tenant: TenantId,
        id: QuestionPackageId,
    ) -> Result<Option<QuestionPackage>, QuestionPackagePortError> {
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        let found = fetch_package(&mut tx, id).await?;
        tx.commit().await.map_err(port)?;
        Ok(found)
    }

    async fn create(
        &self,
        tenant: TenantId,
        new: &NewPackage,
        audit: &AuditEntry,
    ) -> Result<CreatePackageOutcome, QuestionPackagePortError> {
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        let subject = sqlx::query_scalar!(
            "SELECT code FROM subjects
              WHERE tenant_id = $1 AND id = $2 AND deleted_at IS NULL
                FOR SHARE",
            tenant.as_uuid(),
            new.subject_id.as_uuid()
        )
        .fetch_optional(tx.conn())
        .await
        .map_err(port)?;
        let exam_type = sqlx::query_scalar!(
            "SELECT code FROM exam_types
              WHERE tenant_id = $1 AND id = $2 AND deleted_at IS NULL
                FOR SHARE",
            tenant.as_uuid(),
            new.exam_type_id.as_uuid()
        )
        .fetch_optional(tx.conn())
        .await
        .map_err(port)?;
        let (Some(subject), Some(exam_type)) = (subject.as_deref(), exam_type.as_deref()) else {
            return Ok(CreatePackageOutcome::Missing {
                subject: subject.is_none(),
                exam_type: exam_type.is_none(),
            });
        };
        let prefix = package_code_prefix(subject, new.grade, exam_type);
        let number = sqlx::query_scalar!(
            "INSERT INTO question_package_counters (tenant_id, prefix, last_number)
             VALUES ($1, $2, 1)
             ON CONFLICT (tenant_id, prefix)
             DO UPDATE SET last_number = question_package_counters.last_number + 1
             RETURNING last_number",
            tenant.as_uuid(),
            prefix
        )
        .fetch_one(tx.conn())
        .await
        .map_err(port)?;
        let code = package_code(&prefix, u32::try_from(number).map_err(port)?);
        sqlx::query!(
            "INSERT INTO question_packages (tenant_id, id, code, name, subject_id, grade_level,
                                            exam_type_id, owner_id)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
            tenant.as_uuid(),
            new.id.as_uuid(),
            code,
            new.name.as_str(),
            new.subject_id.as_uuid(),
            i16::from(new.grade.get()),
            new.exam_type_id.as_uuid(),
            new.owner_id.as_uuid()
        )
        .execute(tx.conn())
        .await
        .map_err(port)?;
        if let Some(source) = new.copy_from {
            copy_contents(&mut tx, source, new.id, new.owner_id)
                .await
                .map_err(port)?;
        }
        let mut entry = audit.clone();
        entry.details.insert("code".to_owned(), json!(code));
        insert_audit_entry(&mut tx, &entry).await.map_err(port)?;
        let created = fetch_package(&mut tx, new.id)
            .await?
            .ok_or_else(|| port("paket yang baru dibuat tidak terbaca"))?;
        tx.commit().await.map_err(port)?;
        Ok(CreatePackageOutcome::Created(Box::new(created)))
    }

    async fn rename(
        &self,
        tenant: TenantId,
        id: QuestionPackageId,
        name: &PackageName,
        audit: &AuditEntry,
    ) -> Result<Option<QuestionPackage>, QuestionPackagePortError> {
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        let updated = sqlx::query!(
            "UPDATE question_packages SET name = $3, updated_at = now()
              WHERE tenant_id = $1 AND id = $2 AND deleted_at IS NULL",
            tenant.as_uuid(),
            id.as_uuid(),
            name.as_str()
        )
        .execute(tx.conn())
        .await
        .map_err(port)?
        .rows_affected();
        if updated == 0 {
            return Ok(None);
        }
        insert_audit_entry(&mut tx, audit).await.map_err(port)?;
        let package = fetch_package(&mut tx, id).await?;
        tx.commit().await.map_err(port)?;
        Ok(package)
    }

    async fn delete(
        &self,
        tenant: TenantId,
        id: QuestionPackageId,
        audit: &AuditEntry,
    ) -> Result<PackageDeleted, QuestionPackagePortError> {
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        // Dikunci `FOR UPDATE` agar tidak berpacu dengan ujian baru yang mengunci paket `FOR SHARE`.
        let locked = sqlx::query_scalar!(
            "SELECT id FROM question_packages
              WHERE tenant_id = $1 AND id = $2 AND deleted_at IS NULL
                FOR UPDATE",
            tenant.as_uuid(),
            id.as_uuid()
        )
        .fetch_optional(tx.conn())
        .await
        .map_err(port)?;
        if locked.is_none() {
            return Ok(PackageDeleted::NotFound);
        }
        let in_use = sqlx::query_scalar!(
            r#"SELECT EXISTS (
                   SELECT 1 FROM exams
                    WHERE tenant_id = $1 AND package_id = $2 AND deleted_at IS NULL
               ) AS "in_use!""#,
            tenant.as_uuid(),
            id.as_uuid()
        )
        .fetch_one(tx.conn())
        .await
        .map_err(port)?;
        if in_use {
            return Ok(PackageDeleted::InUse);
        }
        sqlx::query!(
            "UPDATE question_packages SET deleted_at = now(), updated_at = now()
              WHERE tenant_id = $1 AND id = $2",
            tenant.as_uuid(),
            id.as_uuid()
        )
        .execute(tx.conn())
        .await
        .map_err(port)?;
        insert_audit_entry(&mut tx, audit).await.map_err(port)?;
        tx.commit().await.map_err(port)?;
        Ok(PackageDeleted::Deleted)
    }

    async fn eligible_recipients(
        &self,
        tenant: TenantId,
        users: &[UserId],
    ) -> Result<Vec<UserId>, QuestionPackagePortError> {
        let ids: Vec<Uuid> = users.iter().map(UserId::as_uuid).collect();
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        let rows = sqlx::query_scalar!(
            "SELECT id FROM users
              WHERE tenant_id = $1 AND id = ANY($2) AND role = 'guru' AND status = 'active'",
            tenant.as_uuid(),
            &ids
        )
        .fetch_all(tx.conn())
        .await
        .map_err(port)?;
        tx.commit().await.map_err(port)?;
        Ok(rows.into_iter().map(UserId::from_uuid).collect())
    }

    async fn list_recipients(
        &self,
        tenant: TenantId,
        query: &RecipientQuery,
    ) -> Result<Vec<ShareRecipient>, QuestionPackagePortError> {
        let after = query.after.as_ref();
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        // Syarat akunnya sama dengan `eligible_recipients`; urutannya sama dengan daftar staf.
        let rows = sqlx::query!(
            r#"SELECT u.id, sp.name AS "name?", u.username
                 FROM users u
                 CROSS JOIN LATERAL (
                     SELECT (SELECT p.name FROM staff_profiles p
                              WHERE p.tenant_id = u.tenant_id AND p.user_id = u.id
                                AND p.deleted_at IS NULL) AS name
                 ) sp
                WHERE u.tenant_id = $1 AND u.role = 'guru' AND u.status = 'active' AND u.id <> $2
                  AND ($3::text IS NULL
                       OR (sp.name IS NULL, COALESCE(sp.name, '') COLLATE natural_sort,
                           u.username COLLATE "C")
                          > ($4::text IS NULL, COALESCE($4, '') COLLATE natural_sort,
                             $3 COLLATE "C"))
                ORDER BY sp.name IS NULL, COALESCE(sp.name, '') COLLATE natural_sort,
                         u.username COLLATE "C"
                LIMIT $5"#,
            tenant.as_uuid(),
            query.owner.as_uuid(),
            after.map(|key| key.username.as_str()),
            after.and_then(|key| key.name.as_deref()),
            i64::from(query.fetch)
        )
        .fetch_all(tx.conn())
        .await
        .map_err(port)?;
        tx.commit().await.map_err(port)?;
        Ok(rows
            .into_iter()
            .map(|row| ShareRecipient {
                user_id: UserId::from_uuid(row.id),
                name: row.name,
                username: row.username,
            })
            .collect())
    }

    async fn replace_shares(
        &self,
        tenant: TenantId,
        id: QuestionPackageId,
        shares: &[PackageShare],
        by: UserId,
        audit: &AuditEntry,
    ) -> Result<Option<QuestionPackage>, QuestionPackagePortError> {
        let mut tx = self.uow.begin(tenant).await.map_err(port)?;
        // Mengunci paket agar dua penggantian bersamaan tidak saling mencampur daftarnya.
        let locked = sqlx::query_scalar!(
            "SELECT id FROM question_packages
              WHERE tenant_id = $1 AND id = $2 AND deleted_at IS NULL
                FOR UPDATE",
            tenant.as_uuid(),
            id.as_uuid()
        )
        .fetch_optional(tx.conn())
        .await
        .map_err(port)?;
        if locked.is_none() {
            return Ok(None);
        }
        sqlx::query!(
            "DELETE FROM question_package_shares WHERE tenant_id = $1 AND package_id = $2",
            tenant.as_uuid(),
            id.as_uuid()
        )
        .execute(tx.conn())
        .await
        .map_err(port)?;
        let users: Vec<Uuid> = shares.iter().map(|share| share.user_id.as_uuid()).collect();
        let modes: Vec<String> = shares
            .iter()
            .map(|share| share.mode.as_str().to_owned())
            .collect();
        sqlx::query!(
            "INSERT INTO question_package_shares (tenant_id, package_id, user_id, mode, created_by)
             SELECT $1, $2, s.user_id, s.mode, $5
               FROM unnest($3::uuid[], $4::text[]) AS s (user_id, mode)",
            tenant.as_uuid(),
            id.as_uuid(),
            &users,
            &modes,
            by.as_uuid()
        )
        .execute(tx.conn())
        .await
        .map_err(port)?;
        insert_audit_entry(&mut tx, audit).await.map_err(port)?;
        let package = fetch_package(&mut tx, id).await?;
        tx.commit().await.map_err(port)?;
        Ok(package)
    }
}
