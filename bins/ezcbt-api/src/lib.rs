//! Composition root `ezcbt-api` (BE §2.1): merakit adapter, use case, dan registri rute (BE §9.9)
//! dari koneksi yang sudah dibuka. Dipakai `main`, uji E2E, dan suite `tests/authz`, sehingga
//! semuanya menjalankan tabel rute yang sama dengan produksi.

use std::sync::Arc;

use api::access::{self, AccessState};
use api::access_manage::{self, ManageState};
use api::accounts::{self, AccountState};
use api::answer_review::{self, AnswerReviewState};
use api::auth::jwt::Tokens;
use api::auth::routes::{self, AuthState};
use api::bootstrap;
use api::devices::{self, DeviceState};
use api::exams::{self, ExamState};
use api::jobs::{self, JobState};
use api::master::classes::ClassState;
use api::master::coded::CodedState;
use api::master::slots::SlotState;
use api::master::students::StudentState;
use api::master::{self, MasterState};
use api::media::{self, MediaState};
use api::monitoring::{self, MonitoringState};
use api::notifications::{self, NotificationState};
use api::passages::{self, PassageState};
use api::photo_import::{self, PhotoImportState};
use api::platform::{self, PlatformConsole, PlatformState};
use api::proctoring::{self, ProctoringState};
use api::question_bank::{self, PackageState, QuestionState};
use api::question_import::{self, QuestionImportState};
use api::router::router;
use api::routing::{Gate, RouteInfo};
use api::school_profile::{self, SchoolProfileState};
use api::settings::{self, SettingsState};
use api::staff::{self, StaffState};
use api::staff_import::{self, StaffImportState};
use api::student::{self, StudentExamState};
use api::student_credentials::{self, StudentCredentialState};
use api::student_import::{self, StudentImportState};
use api::tenancy::TenancyState;
use api::violation_report::{self, ViolationReportState};
use api::ws::{self, Hub, HubConfig, WsState};
use application::access::ManageAccess;
use application::accounts::UnlockAccounts;
use application::answer_review::ReviewAnswers;
use application::devices::ManageDevices;
use application::exam_channels::ExamChannels;
use application::exams::ManageExams;
use application::identity::{EndStudentSessions, RevocationNotice};
use application::job_runs::GetJobRun;
use application::master::ManageAcademicYears;
use application::master::classes::ManageClasses;
use application::master::coded::ManageCoded;
use application::master::slots::ManageSlots;
use application::master::students::ManageStudents;
use application::media::{DownloadMedia, UploadMedia};
use application::media_url::MediaUrls;
use application::monitoring::MonitorExam;
use application::notifications::ReadNotifications;
use application::photo_import::StartPhotoImport;
use application::platform::{Impersonate, PlatformAuth, PlatformTenants};
use application::proctoring::ProctorParticipants;
use application::progress::{ProgressLog, PublishProgress};
use application::question_bank::import::StartQuestionImport;
use application::question_bank::packages::ManagePackages;
use application::question_bank::passages::ManagePassages;
use application::question_bank::questions::ManageQuestions;
use application::realtime::Realtime;
use application::school_profile::ManageSchoolProfile;
use application::settings::ManageSettings;
use application::staff::ManageStaff;
use application::staff_import::StartStaffImport;
use application::student_credentials::ResetCredentials;
use application::student_credentials::reveal::RevealCardPasswords;
use application::student_exams::TakeExams;
use application::student_import::StartStudentImport;
use application::tenancy::{GetTenantProfile, ResolveTenant};
use application::violation_report::ReadViolationReport;
use application::violation_report::export::ExportViolationReport;
use axum::Router;
use infrastructure::archive::ZipArchives;
use infrastructure::cedar::{
    CedarAccessCatalog, CedarAccessReview, CedarAuthorizer, PolicyLibrary,
};
use infrastructure::crypto::KeyRing;
use infrastructure::dragonfly::{
    DragonflyClient, DragonflyGrantCache, DragonflyHostCache, DragonflyLoginCounter,
    DragonflyMessages, DragonflyPublisher, DragonflyReportRateLimiter, DragonflyRevocations,
    DragonflySessionRegistry, DragonflySubscriber, DragonflyTokenAttempts, DragonflyWsTickets,
};
use infrastructure::login_limiter::LoginLimiter;
use infrastructure::password::PasswordHasher;
use infrastructure::postgres::{
    LocalPasswordProvider, PgAcademicYears, PgAccounts, PgAuditLog, PgCardCredentials, PgClasses,
    PgDeviceRequests, PgExamTypes, PgExams, PgExpiredExams, PgLoginAttempts, PgMediaAssets,
    PgMonitoring, PgNotifications, PgParticipants, PgPassages, PgPlatformAuditLog,
    PgPlatformIdentity, PgPlatformUsers, PgPolicyModeStore, PgPool, PgProctoring,
    PgQuestionPackages, PgQuestions, PgRbacStore, PgRooms, PgSchoolProfile, PgSessionRoleStore,
    PgSessionSlots, PgSessionStore, PgSettings, PgStaff, PgStudentCredentials, PgStudentExams,
    PgStudents, PgSubjects, PgTenantDirectory, PgTenantJobs, PgTenantProvisioner, PgTenantRegistry,
    PgViolationReport,
};
use infrastructure::s3::S3Storage;
use infrastructure::spreadsheet::{CalamineSheets, XlsxWriterSheets};

/// Koneksi dan konfigurasi yang sudah divalidasi.
pub struct Deps<'a> {
    /// Terhubung sebagai `ezcbt_app`.
    pub pool: PgPool,
    /// Terhubung sebagai `ezcbt_platform` (BE §5.5): registri tenant dan pengguna platform.
    pub platform_pool: PgPool,
    /// KEK untuk DEK tenant baru (BE §8.6).
    pub keys: KeyRing,
    pub dragonfly: DragonflyClient,
    pub subscriber: DragonflySubscriber,
    pub messages: DragonflyMessages,
    /// Skema dan kebijakan Cedar yang sudah di-parse dan divalidasi (BE §9.7, ADR-0009).
    pub policies: Arc<PolicyLibrary>,
    pub hasher: PasswordHasher,
    pub tokens: Arc<Tokens>,
    pub hub: HubConfig,
    pub tenant_host_cache_ttl_secs: u64,
    pub console_host: &'a str,
    pub primary_domain: &'a str,
    /// Domain induk subdomain bawaan tenant baru (`PLATFORM_BASE_DOMAINS` pertama, PRD 4.3).
    pub base_domain: &'a str,
    /// Object storage media (BE §14; ADR-0003).
    pub storage: S3Storage,
    /// Penerbit dan pemeriksa URL media bertanda tangan (`MEDIA_URL_SECRET`, BE §14).
    pub media_urls: MediaUrls,
}

/// Aplikasi yang siap dilayani.
pub struct App {
    pub router: Router,
    /// Hub WebSocket; dikosongkan saat node berhenti (BE §19.4).
    pub hub: Hub,
    /// Pengirim progres jawaban; dijalankan pemanggil dengan [`api::progress::run`].
    pub progress: PublishProgress<PgMonitoring, DragonflyPublisher>,
    /// Entri registri rute, untuk suite `tests/authz`.
    pub routes: Vec<RouteInfo>,
}

/// Merakit aplikasi. Harus dipanggil di dalam runtime tokio: hub mulai membaca pesan Dragonfly.
pub fn app(deps: Deps<'_>) -> App {
    let Deps {
        pool,
        platform_pool,
        keys,
        dragonfly,
        subscriber,
        messages,
        policies,
        hasher,
        tokens,
        hub,
        tenant_host_cache_ttl_secs,
        console_host,
        primary_domain,
        base_domain,
        storage,
        media_urls,
    } = deps;

    let sessions = PgSessionStore::new(pool.clone());
    let registry = DragonflySessionRegistry::new(dragonfly.clone(), tokens.refresh_ttl());
    let realtime = Realtime::new(
        DragonflyWsTickets::new(dragonfly.clone()),
        sessions.clone(),
        DragonflyRevocations::new(dragonfly.clone()),
        registry.clone(),
        PgSessionRoleStore::new(pool.clone()),
        sessions.clone(),
    );
    let notice = RevocationNotice::new(
        DragonflyRevocations::new(dragonfly.clone()),
        DragonflyPublisher::new(dragonfly.clone()),
        tokens.access_ttl(),
    );
    // Siswa yang dinonaktifkan, dihapus (Q-114), atau dikeluarkan staf (AUTH-07) kehilangan sesinya.
    let student_sessions =
        EndStudentSessions::new(sessions.clone(), registry.clone(), notice.clone());
    let staff_passwords = hasher.clone();
    let card_credentials = PgCardCredentials::new(pool.clone(), keys.clone(), hasher.clone());
    // Satu `CedarAuthorizer` (beserta cache PolicySet-nya) untuk use case dan deklarasi rute.
    let authorizer = Arc::new(CedarAuthorizer::new(
        pool.clone(),
        DragonflyGrantCache::new(dragonfly.clone()),
        Arc::clone(&policies),
    ));
    let exam_channels = ExamChannels::new(
        PgExams::new(pool.clone()),
        PgStudentExams::new(pool.clone()),
        PgMonitoring::new(pool.clone()),
        Arc::clone(&authorizer),
    );
    let hub = Hub::new(realtime, exam_channels, subscriber, hub);
    tokio::spawn(hub.clone().run(messages));
    // Konsol platform (F0-18): pengguna platform di rute `/auth/*` dan middleware registri.
    let platform_users = PgPlatformUsers::new(platform_pool.clone());
    let platform_audit = PgPlatformAuditLog::new(platform_pool.clone());
    let console = PlatformConsole::new(
        PlatformAuth::new(
            PgPlatformIdentity::new(platform_pool.clone(), hasher.clone()),
            platform_users.clone(),
            platform_audit.clone(),
        ),
        Arc::clone(&tokens),
    );
    let platform_state = PlatformState::new(
        PlatformTenants::new(
            PgTenantRegistry::new(platform_pool.clone()),
            PgTenantProvisioner::new(pool.clone()),
            keys,
            hasher.clone(),
            DragonflyHostCache::new(dragonfly.clone(), tenant_host_cache_ttl_secs),
            platform_audit,
            base_domain,
        ),
        Impersonate::new(
            PgTenantRegistry::new(platform_pool),
            platform_users,
            PgAuditLog::new(pool.clone()),
        ),
        Arc::clone(&tokens),
    );

    let login_counter = DragonflyLoginCounter::new(dragonfly.clone());
    let login_limiter =
        LoginLimiter::new(login_counter.clone(), PgLoginAttempts::new(pool.clone()));
    let auth = AuthState::new(
        LocalPasswordProvider::new(pool.clone(), hasher),
        login_limiter.clone(),
        sessions,
        DragonflyRevocations::new(dragonfly.clone()),
        registry.clone(),
        DragonflyPublisher::new(dragonfly.clone()),
        Arc::clone(&tokens),
        PgSessionRoleStore::new(pool.clone()),
        Arc::clone(&authorizer),
    )
    .with_platform(console.clone());
    let gate = Gate::new(auth.authenticator(), Arc::clone(&authorizer)).with_platform(console);
    let manage = ManageState::new(
        ManageAccess::new(
            CedarAccessCatalog::new(pool.clone(), Arc::clone(&policies)),
            PgRbacStore::new(pool.clone()),
            PgPolicyModeStore::new(pool.clone(), Arc::clone(&policies)),
            DragonflyPublisher::new(dragonfly.clone()),
            Arc::clone(&authorizer),
        ),
        auth.authenticator(),
    );
    let master_data = MasterState::new(
        ManageAcademicYears::new(PgAcademicYears::new(pool.clone()), Arc::clone(&authorizer)),
        auth.authenticator(),
    );
    let classes = ClassState::new(
        ManageClasses::new(PgClasses::new(pool.clone()), Arc::clone(&authorizer)),
        auth.authenticator(),
    );
    let subjects = CodedState::new(
        ManageCoded::new(PgSubjects::new(pool.clone()), Arc::clone(&authorizer)),
        auth.authenticator(),
    );
    let exam_types = CodedState::new(
        ManageCoded::new(PgExamTypes::new(pool.clone()), Arc::clone(&authorizer)),
        auth.authenticator(),
    );
    let session_slots = SlotState::new(
        ManageSlots::new(PgSessionSlots::new(pool.clone()), Arc::clone(&authorizer)),
        auth.authenticator(),
    );
    let rooms = SlotState::new(
        ManageSlots::new(PgRooms::new(pool.clone()), Arc::clone(&authorizer)),
        auth.authenticator(),
    );
    let students = StudentState::new(
        ManageStudents::new(
            PgStudents::new(pool.clone()),
            card_credentials.clone(),
            student_sessions.clone(),
            login_limiter.clone(),
            Arc::clone(&authorizer),
        ),
        auth.authenticator(),
        media_urls.clone(),
    );
    let staff_state = StaffState::new(
        ManageStaff::new(
            PgStaff::new(pool.clone()),
            staff_passwords,
            notice,
            login_limiter,
            Arc::clone(&authorizer),
        ),
        auth.authenticator(),
    );
    let account_state = AccountState::new(
        UnlockAccounts::new(
            PgAccounts::new(pool.clone(), login_counter),
            Arc::clone(&authorizer),
        ),
        auth.authenticator(),
    );
    let student_credential_state = StudentCredentialState::new(
        ResetCredentials::new(
            PgStudentCredentials::new(pool.clone()),
            card_credentials.clone(),
            student_sessions.clone(),
            Arc::clone(&authorizer),
        ),
        RevealCardPasswords::new(card_credentials.clone(), Arc::clone(&authorizer)),
        auth.authenticator(),
    );
    let staff_import_state = StaffImportState::new(
        StartStaffImport::new(
            storage.clone(),
            CalamineSheets,
            PgTenantJobs::new(pool.clone()),
            Arc::clone(&authorizer),
        ),
        auth.authenticator(),
    );
    let student_import_state = StudentImportState::new(
        StartStudentImport::new(
            storage.clone(),
            CalamineSheets,
            PgTenantJobs::new(pool.clone()),
            Arc::clone(&authorizer),
        ),
        auth.authenticator(),
    );
    let photo_import_state = PhotoImportState::new(
        StartPhotoImport::new(
            storage.clone(),
            ZipArchives,
            PgTenantJobs::new(pool.clone()),
            Arc::clone(&authorizer),
        ),
        auth.authenticator(),
    );
    let question_import_state = QuestionImportState::new(
        StartQuestionImport::new(
            storage.clone(),
            ManagePackages::new(
                PgQuestionPackages::new(pool.clone()),
                Arc::clone(&authorizer),
            ),
            PgQuestions::new(pool.clone()),
            PgTenantJobs::new(pool.clone()),
        ),
        auth.authenticator(),
    );
    let job_state = JobState::new(
        GetJobRun::new(PgTenantJobs::new(pool.clone())),
        auth.authenticator(),
    );
    let notification_state = NotificationState::new(
        ReadNotifications::new(
            PgNotifications::new(pool.clone()),
            PgSessionRoleStore::new(pool.clone()),
            Arc::clone(&authorizer),
        ),
        auth.authenticator(),
    );
    let school_profile_state = SchoolProfileState::new(
        ManageSchoolProfile::new(
            PgSchoolProfile::new(pool.clone()),
            storage.clone(),
            Arc::clone(&authorizer),
        ),
        media_urls.clone(),
        auth.authenticator(),
    );
    let media_state = MediaState::new(
        UploadMedia::new(
            storage.clone(),
            PgMediaAssets::new(pool.clone()),
            Arc::clone(&authorizer),
        ),
        DownloadMedia::new(
            storage,
            PgMediaAssets::new(pool.clone()),
            media_urls.clone(),
        ),
        media_urls.clone(),
        auth.authenticator(),
    );
    let packages = PackageState::new(
        ManagePackages::new(
            PgQuestionPackages::new(pool.clone()),
            Arc::clone(&authorizer),
        ),
        auth.authenticator(),
    );
    let questions = QuestionState::new(
        ManageQuestions::new(
            ManagePackages::new(
                PgQuestionPackages::new(pool.clone()),
                Arc::clone(&authorizer),
            ),
            PgQuestions::new(pool.clone()),
        ),
        media_urls.clone(),
        auth.authenticator(),
    );
    let passage_state = PassageState::new(
        ManagePassages::new(
            ManagePackages::new(
                PgQuestionPackages::new(pool.clone()),
                Arc::clone(&authorizer),
            ),
            PgPassages::new(pool.clone()),
        ),
        media_urls.clone(),
        auth.authenticator(),
    );
    let exam_state = ExamState::new(
        ManageExams::new(
            ManagePackages::new(
                PgQuestionPackages::new(pool.clone()),
                Arc::clone(&authorizer),
            ),
            PgExams::new(pool.clone()),
        ),
        auth.authenticator(),
    );
    let settings_state = SettingsState::new(
        ManageSettings::new(
            PgSettings::new(pool.clone()),
            PgExpiredExams::new(pool.clone()),
            DragonflyHostCache::new(dragonfly.clone(), tenant_host_cache_ttl_secs),
            DragonflyPublisher::new(dragonfly.clone()),
            Arc::clone(&authorizer),
        ),
        auth.authenticator(),
    );
    let device_state = DeviceState::new(
        ManageDevices::new(
            PgExams::new(pool.clone()),
            PgDeviceRequests::new(pool.clone()),
            student_sessions.clone(),
            DragonflyPublisher::new(dragonfly.clone()),
            Arc::clone(&authorizer),
        ),
        auth.authenticator(),
    );
    let monitoring_state = MonitoringState::new(
        MonitorExam::new(
            PgExams::new(pool.clone()),
            PgMonitoring::new(pool.clone()),
            registry,
            Arc::clone(&authorizer),
        ),
        auth.authenticator(),
    );
    let violation_report_state = ViolationReportState::new(
        ReadViolationReport::new(
            PgExams::new(pool.clone()),
            PgViolationReport::new(pool.clone()),
            Arc::clone(&authorizer),
        ),
        ExportViolationReport::new(
            PgExams::new(pool.clone()),
            PgViolationReport::new(pool.clone()),
            Arc::clone(&authorizer),
            XlsxWriterSheets,
            PgAuditLog::new(pool.clone()),
        ),
        auth.authenticator(),
    );
    let proctoring_state = ProctoringState::new(
        ProctorParticipants::new(
            PgExams::new(pool.clone()),
            PgProctoring::new(pool.clone()),
            student_sessions,
            DragonflyPublisher::new(dragonfly.clone()),
            Arc::clone(&authorizer),
        ),
        auth.authenticator(),
    );
    let answer_review_state = AnswerReviewState::new(
        ReviewAnswers::new(
            PgExams::new(pool.clone()),
            PgMonitoring::new(pool.clone()),
            ManagePackages::new(
                PgQuestionPackages::new(pool.clone()),
                Arc::clone(&authorizer),
            ),
        ),
        media_urls.clone(),
        auth.authenticator(),
    );
    let progress_log = ProgressLog::default();
    let progress = PublishProgress::new(
        progress_log.clone(),
        PgMonitoring::new(pool.clone()),
        DragonflyPublisher::new(dragonfly.clone()),
    );
    let student_exam_state = StudentExamState::new(
        TakeExams::new(
            PgStudentExams::new(pool.clone()),
            PgParticipants::new(pool.clone()),
            DragonflyTokenAttempts::new(dragonfly.clone()),
            DragonflyReportRateLimiter::new(dragonfly.clone()),
            DragonflyPublisher::new(dragonfly.clone()),
            progress_log,
            Arc::clone(&authorizer),
        ),
        media_urls,
        auth.authenticator(),
    );
    let review = AccessState::new(
        CedarAccessReview::new(pool.clone(), policies),
        authorizer,
        auth.authenticator(),
    );
    let realtime_routes = ws::routes(WsState::new(hub.clone(), auth.authenticator()));

    let directory = PgTenantDirectory::new(pool);
    let table = bootstrap::routes(GetTenantProfile::new(directory.clone()), console_host)
        .merge(routes::routes(auth))
        .merge(access::routes(review))
        .merge(access_manage::routes(manage))
        .merge(master::routes(master_data))
        .merge(master::classes::routes(classes))
        .merge(master::coded::subject_routes(subjects))
        .merge(master::coded::exam_type_routes(exam_types))
        .merge(master::slots::session_slot_routes(session_slots))
        .merge(master::slots::room_routes(rooms))
        .merge(master::students::routes(students))
        .merge(settings::routes(settings_state))
        .merge(school_profile::routes(school_profile_state))
        .merge(staff::routes(staff_state))
        .merge(accounts::routes(account_state))
        .merge(student_credentials::routes(student_credential_state))
        .merge(staff_import::routes(staff_import_state))
        .merge(student_import::routes(student_import_state))
        .merge(photo_import::routes(photo_import_state))
        .merge(jobs::routes(job_state))
        .merge(notifications::routes(notification_state))
        .merge(media::routes(media_state))
        .merge(question_bank::routes(packages))
        .merge(question_bank::question_routes(questions))
        .merge(question_import::routes(question_import_state))
        .merge(passages::routes(passage_state))
        .merge(exams::routes(exam_state))
        .merge(devices::routes(device_state))
        .merge(monitoring::routes(monitoring_state))
        .merge(violation_report::routes(violation_report_state))
        .merge(proctoring::routes(proctoring_state))
        .merge(answer_review::routes(answer_review_state))
        .merge(student::routes(student_exam_state))
        .merge(realtime_routes)
        .merge(platform::routes(platform_state));
    let route_list = table.routes().to_vec();

    let cache = DragonflyHostCache::new(dragonfly, tenant_host_cache_ttl_secs);
    let tenancy = TenancyState::new(
        ResolveTenant::new(directory, cache),
        tokens,
        Some(console_host),
        primary_domain,
    );
    App {
        router: router(tenancy, gate, table),
        hub,
        progress,
        routes: route_list,
    }
}
