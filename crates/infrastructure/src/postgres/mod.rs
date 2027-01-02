//! Adapter PostgreSQL (BE §6.3). Query eksplisit dengan `sqlx::query!`/`query_as!`, mode offline
//! (`.sqlx/`). Tipe pool tidak diekspos ke `api` atau `application` (BE §5.4).

pub mod access;
pub mod accounts;
mod answers;
pub mod audit;
pub mod authz;
pub mod authz_review;
pub mod auto_submit;
pub mod device_requests;
mod devices;
pub mod exams;
mod idempotency;
pub mod identity;
pub mod job_runs;
pub mod jobs;
pub mod logins;
pub mod master;
pub mod media;
pub mod monitoring;
pub mod notifications;
pub mod participants;
pub mod passages;
pub mod platform;
pub mod platform_users;
pub mod proctoring;
pub mod provision;
pub mod question_packages;
pub mod questions;
pub mod rbac;
pub mod school_profile;
mod scoring;
pub mod session_roles;
pub mod settings;
pub mod staff;
pub mod student_credentials;
pub mod student_exams;
pub mod students;
pub mod tenancy;
pub mod tenant_tx;
pub mod violation_report;

use std::str::FromStr;

use sqlx::postgres::{PgConnectOptions, PgPoolOptions};

pub use accounts::PgAccounts;
pub use audit::{PgAuditLog, PgPlatformAuditLog};
pub use authz::{PgAuthzEpochs, PgPolicyModeStore};
pub use auto_submit::PgExpiredExams;
pub use device_requests::PgDeviceRequests;
pub use exams::PgExams;
pub use identity::{LocalPasswordProvider, PgLoginAttempts, PgSessionStore};
pub use job_runs::PgTenantJobs;
pub use jobs::{PgJobQueue, PgPartitionMaintenance};
pub use logins::PgLoginRosters;
pub use master::{PgAcademicYears, PgClasses, PgExamTypes, PgRooms, PgSessionSlots, PgSubjects};
pub use media::PgMediaAssets;
pub use monitoring::PgMonitoring;
pub use notifications::PgNotifications;
pub use participants::PgParticipants;
pub use passages::PgPassages;
pub use platform::PgTenantRegistry;
pub use platform_users::{PgPlatformIdentity, PgPlatformUsers};
pub use proctoring::PgProctoring;
pub use provision::PgTenantProvisioner;
pub use question_packages::PgQuestionPackages;
pub use questions::PgQuestions;
pub use rbac::PgRbacStore;
pub use school_profile::PgSchoolProfile;
pub use session_roles::PgSessionRoleStore;
pub use settings::PgSettings;
pub use sqlx::PgPool;
pub use staff::PgStaff;
pub use student_credentials::PgStudentCredentials;
pub use student_exams::PgStudentExams;
pub use students::{PgCardCredentials, PgStudents};
pub use tenancy::PgTenantDirectory;
pub use tenant_tx::{PgTenantUnitOfWork, TenantTx};
pub use violation_report::PgViolationReport;

/// Galat adapter PostgreSQL (BE §5.4).
#[derive(Debug, thiserror::Error)]
pub enum InfraError {
    #[error("galat database: {0}")]
    Database(#[from] sqlx::Error),
}

/// Satu-satunya pembuat pool PostgreSQL aplikasi (ADR-0005), untuk role `ezcbt_app`,
/// `ezcbt_platform`, dan `ezcbt_worker` yang terhubung lewat PgBouncer mode transaksi.
///
/// - `extra_float_digits` tidak dikirim saat startup karena PgBouncer menolaknya. Server memakai
///   bawaannya (`1` sejak PostgreSQL 12, presisi penuh terpendek).
/// - Cache statement sqlx dibiarkan bawaan. PgBouncer wajib `max_prepared_statements` > 0;
///   `statement_cache_capacity(0)` dilarang karena gagal di luar transaksi.
pub async fn connect_pool(
    url: &str,
    max_connections: u32,
    min_connections: u32,
) -> Result<PgPool, InfraError> {
    let options = PgConnectOptions::from_str(url)?.extra_float_digits(None);
    let pool = PgPoolOptions::new()
        .max_connections(max_connections)
        .min_connections(min_connections)
        .connect_with(options)
        .await?;
    Ok(pool)
}
