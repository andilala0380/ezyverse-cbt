//! Job latar. Main tipis: hanya merakit dependensi (BE §2.1).

use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;

use anyhow::Context;
use application::identity::RevocationNotice;
use application::logins::SweepLogins;
use application::photo_import::RunPhotoImport;
use application::question_bank::import::RunQuestionImport;
use application::staff_import::RunStaffImport;
use application::student_import::RunStudentImport;
use infrastructure::archive::ZipArchives;
use infrastructure::crypto::KeyRing;
use infrastructure::dragonfly::{
    self, DragonflyLoginTracker, DragonflyPublisher, DragonflyRevocations,
};
use infrastructure::observability::{self, ObservabilityConfig};
use infrastructure::password::PasswordHasher;
use infrastructure::postgres::{
    PgAuthzEpochs, PgCardCredentials, PgExpiredExams, PgJobQueue, PgLoginRosters, PgNotifications,
    PgPartitionMaintenance, PgQuestions, PgStaff, PgStudents, PgTenantJobs, connect_pool,
};
use infrastructure::s3::S3Storage;
use infrastructure::spreadsheet::CalamineSheets;
use shared::config::WorkerConfig;
use worker::assignment_expiry::AssignmentExpiryJob;
use worker::auto_submit::AutoSubmitJob;
use worker::import_photos::ImportPhotosJob;
use worker::import_questions::ImportQuestionsJob;
use worker::import_staff::ImportStaffJob;
use worker::import_students::ImportStudentsJob;
use worker::partition::PartitionMaintenanceJob;
use worker::presence_sweep;
use worker::retention::RetentionPurgeJob;
use worker::runner::{JobHandler, Runner, RunnerSettings};

fn main() -> ExitCode {
    // Konfigurasi dibaca paling awal: nilai wajib yang kosong menghentikan proses (BE §4).
    let config = match WorkerConfig::from_env() {
        Ok(config) => config,
        Err(error) => {
            eprintln!("{error}");
            return ExitCode::FAILURE;
        }
    };
    let runtime = match tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime,
        Err(error) => {
            eprintln!("runtime tokio gagal dibuat: {error}");
            return ExitCode::FAILURE;
        }
    };
    match runtime.block_on(run(config)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("ezcbt-worker berhenti: {error:#}");
            ExitCode::FAILURE
        }
    }
}

async fn run(config: WorkerConfig) -> anyhow::Result<()> {
    let _observability = observability::init(ObservabilityConfig {
        service_name: "ezcbt-worker",
        log_filter: &config.common.log_filter,
        otlp_endpoint: config.common.otlp_endpoint.as_deref(),
        metrics_listen_addr: config.common.metrics_listen_addr,
    })
    .context("observability gagal dipasang")?;

    let pool = connect_pool(
        config.queue_url.expose(),
        config.max_connections,
        config.min_connections,
    )
    .await
    .context("gagal terhubung ke PostgreSQL sebagai ezcbt_worker")?;

    let app_pool = connect_pool(
        config.app_url.expose(),
        config.max_connections,
        config.min_connections,
    )
    .await
    .context("gagal terhubung ke PostgreSQL sebagai ezcbt_app")?;
    let dragonfly = dragonfly::connect(
        config.dragonfly_url.expose(),
        Duration::from_millis(config.dragonfly_command_timeout_ms),
    )
    .await
    .context("gagal terhubung ke Dragonfly")?;

    let hasher = PasswordHasher::new(&config.password_hash)
        .await
        .context("PASSWORD_HASH_* tidak valid")?;
    let import_students = RunStudentImport::new(
        S3Storage::new(&config.s3),
        CalamineSheets,
        PgTenantJobs::new(app_pool.clone()),
        PgStudents::new(app_pool.clone()),
        PgCardCredentials::new(
            app_pool.clone(),
            KeyRing::from_config(&config.kek),
            hasher.clone(),
        ),
        DragonflyPublisher::new(dragonfly.clone()),
    );
    let import_staff = RunStaffImport::new(
        S3Storage::new(&config.s3),
        CalamineSheets,
        PgTenantJobs::new(app_pool.clone()),
        PgStaff::new(app_pool.clone()),
        hasher,
        RevocationNotice::new(
            DragonflyRevocations::new(dragonfly.clone()),
            DragonflyPublisher::new(dragonfly.clone()),
            Duration::from_secs(config.access_ttl_secs),
        ),
        DragonflyPublisher::new(dragonfly.clone()),
    );
    let import_photos = RunPhotoImport::new(
        S3Storage::new(&config.s3),
        ZipArchives,
        PgTenantJobs::new(app_pool.clone()),
        PgStudents::new(app_pool.clone()),
        DragonflyPublisher::new(dragonfly.clone()),
        config.photo_max_bytes,
    );
    let import_questions = RunQuestionImport::new(
        S3Storage::new(&config.s3),
        PgQuestions::new(app_pool.clone()),
        PgTenantJobs::new(app_pool.clone()),
        DragonflyPublisher::new(dragonfly.clone()),
    );

    let sweep = SweepLogins::new(
        PgLoginRosters::new(app_pool.clone()),
        DragonflyLoginTracker::new(dragonfly.clone()),
        DragonflyPublisher::new(dragonfly.clone()),
    );

    let handlers: Vec<Arc<dyn JobHandler>> = vec![
        Arc::new(PartitionMaintenanceJob::new(PgPartitionMaintenance::new(
            pool.clone(),
        ))),
        Arc::new(AssignmentExpiryJob::new(
            PgAuthzEpochs::new(app_pool.clone()),
            DragonflyPublisher::new(dragonfly.clone()),
        )),
        Arc::new(AutoSubmitJob::new(
            PgExpiredExams::new(app_pool.clone()),
            DragonflyPublisher::new(dragonfly),
        )),
        Arc::new(RetentionPurgeJob::new(PgNotifications::new(app_pool))),
        Arc::new(ImportStudentsJob::new(import_students)),
        Arc::new(ImportStaffJob::new(import_staff)),
        Arc::new(ImportPhotosJob::new(import_photos)),
        Arc::new(ImportQuestionsJob::new(import_questions)),
    ];
    let worker_id = format!(
        "ezcbt-worker:{}:{}",
        std::process::id(),
        uuid::Uuid::new_v4()
    );
    let runner = Runner::new(
        Arc::new(PgJobQueue::new(pool)),
        worker_id.clone(),
        RunnerSettings {
            poll_interval: Duration::from_millis(config.poll_interval_ms),
            batch_size: config.batch_size,
            lease: Duration::from_secs(config.lease_secs),
        },
        handlers,
    );
    tracing::info!(%worker_id, "ezcbt-worker siap");
    // Sinyal berhenti sampai ke keduanya bersamaan; putaran yang sedang berjalan diselesaikan.
    let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
    let sweeping = tokio::spawn(presence_sweep::run(sweep, async {
        let _ = stopped.await;
    }));
    runner
        .run(async {
            shutdown_signal().await;
            let _ = stop.send(());
        })
        .await;
    sweeping.await.context("pemeriksaan Sudah Masuk panik")?;
    Ok(())
}

/// Ctrl+C, atau SIGTERM dari pengelola proses.
async fn shutdown_signal() {
    let ctrl_c = async {
        if let Err(error) = tokio::signal::ctrl_c().await {
            tracing::error!(%error, "sinyal Ctrl+C tidak bisa dipasang");
            std::future::pending::<()>().await;
        }
    };
    #[cfg(unix)]
    let terminate = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut signal) => {
                signal.recv().await;
            }
            Err(error) => {
                tracing::error!(%error, "sinyal SIGTERM tidak bisa dipasang");
                std::future::pending::<()>().await;
            }
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();
    tokio::select! {
        () = ctrl_c => {},
        () = terminate => {},
    }
    tracing::info!("ezcbt-worker berhenti: menunggu job yang sedang berjalan");
}
