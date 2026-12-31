//! Realtime (BE §11, ADR-0007): penerbitan event, langganan kanal per node, dan tiket WebSocket.
//! Implementasi di `infrastructure`.

use std::future::Future;
use std::time::Duration;

use domain::anticheat::{IndicatorKind, ViolationKind};
use domain::device::DeviceEventKind;
use domain::exam::ExamId;
use domain::identity::{SessionId, UserId};
use domain::participant::{MonitorStatus, ParticipantId, TIME_OVER};
use domain::student::StudentId;
use domain::tenant::TenantId;
use domain::warning::WarningId;
use serde_json::{Value, json};
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;
use uuid::Uuid;

use super::identity::PortError;

/// Umur tiket WebSocket (BE §11.1).
pub const WS_TICKET_TTL: Duration = Duration::from_secs(30);

/// Kanal siaran platform ke semua staf (BE §11.3).
pub const PLATFORM_BROADCAST: &str = "platform:broadcast";

/// Kanal Dragonfly topik tenant: `t:{tid}:{topic}` (BE §11.3).
pub fn tenant_channel(tenant: TenantId, topic: &str) -> String {
    format!("t:{tenant}:{topic}")
}

/// Nilai `at` amplop: `2026-12-01T08:15:02.120Z` (BE §11.4).
pub fn timestamp(at: OffsetDateTime) -> String {
    let at = at.to_offset(time::UtcOffset::UTC);
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:03}Z",
        at.year(),
        u8::from(at.month()),
        at.day(),
        at.hour(),
        at.minute(),
        at.second(),
        at.millisecond()
    )
}

/// Penerima `authz_changed` (BE §9.8): staf (frontend memuat ulang menu), kanal internal antar
/// node (cache izin dibuang, langganan dievaluasi ulang), dan satu pengguna yang mengganti peran
/// aktif sesinya (Q-086).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuthzAudience {
    Staff,
    Internal,
    User(UserId),
}

/// Penerima `violation` dan `system_notice` (PRD 7.3): staf ujian dan staf tenant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StaffAudience {
    ExamStaff,
    Staff,
}

/// Isi `device_event` (PRD 7.3; Q-157): login siswa yang menyangkut perangkat lain. Memuat nama
/// karena kartunya tampil di semua halaman staf, tanpa daftar peserta.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceNotice {
    pub kind: DeviceEventKind,
    pub student: StudentId,
    pub student_name: String,
    pub class_name: String,
    /// Ujian siswa hari itu.
    pub exam: Option<ExamId>,
    /// `None` bila siswa belum mulai.
    pub participant: Option<ParticipantId>,
    pub device_label: Option<String>,
    pub previous_device_label: Option<String>,
}

/// Event katalog PRD 7.3 yang sudah dipakai.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// Sesi `session` milik `user` dicabut (PRD AUTH-09).
    ForceLogout { user: UserId, session: SessionId },
    /// Data otorisasi tenant berubah dan `authz_epoch` naik (BE §9.8, Q-068). Data kosong.
    AuthzChanged(AuthzAudience),
    /// Progres job on-demand untuk pembuatnya (Q-115), digabung paling banyak satu per detik.
    JobProgress {
        user: UserId,
        job: Uuid,
        kind: &'static str,
        status: &'static str,
        processed: u32,
        total: u32,
    },
    /// Status peserta berubah, untuk staf ujian (PRD 7.3; Q-131; ADR-0024).
    ParticipantStatus {
        exam: ExamId,
        /// `None` bila siswa belum punya baris peserta; klien mencocokkan lewat `student`.
        participant: Option<ParticipantId>,
        student: StudentId,
        status: MonitorStatus,
    },
    /// Jawaban peserta `exam` berubah (PRD 7.3; ADR-0026). Digabung node penerima menjadi
    /// `progress_batch`, tidak diteruskan ke klien.
    ParticipantProgress {
        exam: ExamId,
        participants: Vec<ParticipantProgress>,
    },
    /// Pelanggaran tercatat beserta strike sesudahnya (PRD 7.3; Q-134), dikirim sekali per
    /// penerima.
    Violation {
        audience: StaffAudience,
        exam: ExamId,
        participant: ParticipantId,
        student: StudentId,
        kind: ViolationKind,
        strikes: i64,
        strike_limit: i64,
        /// Pelanggaran ini memblokir siswa.
        blocked: bool,
        /// Nama ikut dikirim karena kartunya tampil di semua halaman staf (ADR-0033).
        student_name: String,
        class_name: String,
        exam_title: String,
    },
    /// Indikasi fokus tercatat untuk staf ujian (PRD 7.3; Q-134).
    FocusIndicator {
        exam: ExamId,
        participant: ParticipantId,
        student: StudentId,
        kind: IndicatorKind,
        count: i64,
    },
    /// Login siswa yang menyangkut perangkat lain, ke kanal staf tenant atau staf ujian `exam`.
    Device {
        exam: Option<ExamId>,
        notice: DeviceNotice,
    },
    /// Permintaan perangkat `students` di `exam` diputuskan (ADR-0022, ADR-0033), dikirim sekali per
    /// penerima: layar pengawas ujian itu memuat ulang daftarnya, kartu staf lain menghapus barisnya.
    DeviceDecided {
        audience: StaffAudience,
        exam: ExamId,
        students: Vec<StudentId>,
    },
    /// Teguran pengawas untuk siswa `user` (PRC-03, STU-11; ADR-0028).
    ProctorWarning {
        user: UserId,
        exam: ExamId,
        id: WarningId,
        message: String,
        sent_at: OffsetDateTime,
    },
    /// *Tambah Waktu* (PRC-04, STU-10; ADR-0029) untuk siswa `user`, atau semua siswa ujian itu bila
    /// `None`. Tenggat berbeda tiap siswa, sehingga klien memuat ulang `state`.
    TimeExtension {
        user: Option<UserId>,
        exam: ExamId,
        minutes: i32,
        reason: Option<String>,
    },
    /// Blokir siswa `user` dibuka (PRC-05; ADR-0030).
    Unblocked { user: UserId, exam: ExamId },
    /// Ujian siswa `user` dibuka kembali (PRC-06; ADR-0030).
    Reopened { user: UserId, exam: ExamId },
    /// Ujian siswa `user` dikumpulkan staf atau sistem (PRC-07, PRC-10; ADR-0031).
    ForceSubmitted {
        user: UserId,
        exam: ExamId,
        /// Oleh sistem karena waktunya habis (Q-171).
        time_over: bool,
    },
    /// `count` peserta `exam` dikumpulkan otomatis dalam satu putaran (PRC-10, NTF-04; Q-171),
    /// dikirim sekali per penerima.
    AutoSubmitted {
        audience: StaffAudience,
        exam: ExamId,
        exam_title: String,
        count: u32,
    },
    /// Siswa `user` dikeluarkan dari ujian (PRC-08; ADR-0031). Diterbitkan sebelum
    /// [`Self::ForceLogout`], yang menutup koneksinya.
    Kicked { user: UserId, exam: ExamId },
    /// `user` memulai atau melanjutkan `exam` (ADR-0023): node pemegang soketnya mengikutkannya ke
    /// `exam:{eid}:students`. Hanya antar node, tidak pernah diteruskan ke klien.
    ExamJoined { user: UserId, exam: ExamId },
}

/// Jumlah mutlak, bukan selisih, sehingga event yang hilang tidak membuat angka berikutnya salah.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ParticipantProgress {
    pub participant: ParticipantId,
    pub student: StudentId,
    /// Soal yang jawabannya tidak kosong.
    pub answered: u32,
    /// Soal bertanda ragu-ragu.
    pub doubtful: u32,
}

impl Event {
    /// `false`: diterbitkan tanpa menaikkan `seq` kanalnya (ADR-0026).
    pub fn sequenced(&self) -> bool {
        !matches!(self, Self::ParticipantProgress { .. })
    }

    /// Nama event (`type` di amplop BE §11.4).
    pub fn kind(&self) -> &'static str {
        match self {
            Self::ForceLogout { .. } => "force_logout",
            Self::AuthzChanged(_) => "authz_changed",
            Self::JobProgress { .. } => "job_progress",
            Self::ParticipantStatus { .. } => "participant_status",
            Self::ParticipantProgress { .. } => "participant_progress",
            Self::Violation { .. } => "violation",
            Self::FocusIndicator { .. } => "focus_indicator",
            Self::Device { .. } | Self::DeviceDecided { .. } => "device_event",
            Self::ProctorWarning { .. } => "proctor_warning",
            Self::TimeExtension { .. } => "time_extension",
            Self::Unblocked { .. } => "unblocked",
            Self::Reopened { .. } => "reopened",
            Self::ForceSubmitted { .. } => "force_submitted",
            Self::AutoSubmitted { .. } => "system_notice",
            Self::Kicked { .. } => "kick",
            Self::ExamJoined { .. } => "exam_joined",
        }
    }

    /// Topik tanpa awalan tenant: kanal = `t:{tid}:{topic}` (BE §11.3).
    pub fn topic(&self) -> String {
        match self {
            Self::ForceLogout { user, .. } => format!("user:{user}"),
            Self::AuthzChanged(AuthzAudience::Staff) => "staff".to_owned(),
            Self::AuthzChanged(AuthzAudience::Internal) | Self::ExamJoined { .. } => {
                "internal".to_owned()
            }
            Self::AuthzChanged(AuthzAudience::User(user)) => format!("user:{user}"),
            Self::JobProgress { user, .. }
            | Self::ProctorWarning { user, .. }
            | Self::Unblocked { user, .. }
            | Self::Reopened { user, .. }
            | Self::ForceSubmitted { user, .. }
            | Self::Kicked { user, .. }
            | Self::TimeExtension {
                user: Some(user), ..
            } => format!("user:{user}"),
            Self::TimeExtension {
                user: None, exam, ..
            } => format!("exam:{exam}:students"),
            Self::ParticipantStatus { exam, .. }
            | Self::ParticipantProgress { exam, .. }
            | Self::Violation {
                audience: StaffAudience::ExamStaff,
                exam,
                ..
            }
            | Self::AutoSubmitted {
                audience: StaffAudience::ExamStaff,
                exam,
                ..
            }
            | Self::FocusIndicator { exam, .. }
            | Self::Device {
                exam: Some(exam), ..
            }
            | Self::DeviceDecided {
                audience: StaffAudience::ExamStaff,
                exam,
                ..
            } => format!("exam:{exam}:staff"),
            Self::Violation {
                audience: StaffAudience::Staff,
                ..
            }
            | Self::AutoSubmitted {
                audience: StaffAudience::Staff,
                ..
            }
            | Self::DeviceDecided {
                audience: StaffAudience::Staff,
                ..
            }
            | Self::Device { exam: None, .. } => "staff".to_owned(),
        }
    }

    /// `data` di amplop.
    pub fn data(&self) -> Value {
        match self {
            Self::ForceLogout { session, .. } => json!({ "session_id": session.to_string() }),
            Self::AuthzChanged(_) => json!({}),
            Self::JobProgress {
                job,
                kind,
                status,
                processed,
                total,
                ..
            } => json!({
                "job_id": job.to_string(),
                "kind": kind,
                "status": status,
                "processed": processed,
                "total": total,
            }),
            Self::ParticipantStatus {
                exam,
                participant,
                student,
                status,
            } => json!({
                "participant_id": participant.map(|id| id.to_string()),
                "exam_id": exam.to_string(),
                "student_id": student.to_string(),
                "status": status.as_str(),
            }),
            Self::ParticipantProgress { exam, participants } => json!({
                "exam_id": exam.to_string(),
                "participants": participants
                    .iter()
                    .map(|progress| json!({
                        "participant_id": progress.participant.to_string(),
                        "student_id": progress.student.to_string(),
                        "answered": progress.answered,
                        "doubtful": progress.doubtful,
                    }))
                    .collect::<Vec<_>>(),
            }),
            Self::Violation {
                exam,
                participant,
                student,
                kind,
                strikes,
                strike_limit,
                blocked,
                student_name,
                class_name,
                exam_title,
                ..
            } => json!({
                "exam_id": exam.to_string(),
                "participant_id": participant.to_string(),
                "student_id": student.to_string(),
                "type": kind.as_str(),
                "strikes": strikes,
                "strike_limit": strike_limit,
                "blocked": blocked,
                "student_name": student_name,
                "class_name": class_name,
                "exam_title": exam_title,
            }),
            Self::FocusIndicator {
                exam,
                participant,
                student,
                kind,
                count,
            } => json!({
                "exam_id": exam.to_string(),
                "participant_id": participant.to_string(),
                "student_id": student.to_string(),
                "type": kind.as_str(),
                "count": count,
            }),
            Self::Device { notice, .. } => json!({
                "kind": notice.kind.as_str(),
                "student_id": notice.student.to_string(),
                "student_name": notice.student_name,
                "class_name": notice.class_name,
                "exam_id": notice.exam.map(|id| id.to_string()),
                "participant_id": notice.participant.map(|id| id.to_string()),
                "device_label": notice.device_label,
                "previous_device_label": notice.previous_device_label,
            }),
            Self::DeviceDecided { exam, students, .. } => json!({
                "kind": DeviceEventKind::Decided.as_str(),
                "exam_id": exam.to_string(),
                "student_ids": students.iter().map(ToString::to_string).collect::<Vec<_>>(),
            }),
            Self::ProctorWarning {
                exam,
                id,
                message,
                sent_at,
                ..
            } => json!({
                "id": id.to_string(),
                "exam_id": exam.to_string(),
                "message": message,
                "sent_at": sent_at.format(&Rfc3339).unwrap_or_default(),
            }),
            Self::TimeExtension {
                exam,
                minutes,
                reason,
                ..
            } => json!({
                "exam_id": exam.to_string(),
                "minutes": minutes,
                "reason": reason,
            }),
            Self::ForceSubmitted {
                exam, time_over, ..
            } => json!({
                "exam_id": exam.to_string(),
                "reason": time_over.then_some(TIME_OVER),
            }),
            Self::AutoSubmitted {
                exam,
                exam_title,
                count,
                ..
            } => json!({
                "kind": "auto_submit",
                "exam_id": exam.to_string(),
                "exam_title": exam_title,
                "count": count,
            }),
            Self::Unblocked { exam, .. }
            | Self::Reopened { exam, .. }
            | Self::Kicked { exam, .. } => {
                json!({ "exam_id": exam.to_string() })
            }
            Self::ExamJoined { user, exam } => json!({
                "user_id": user.to_string(),
                "exam_id": exam.to_string(),
            }),
        }
    }
}

/// Upaya terbaik: kegagalan dicatat adapter. Klien yang tertinggal mengambil snapshot (FE §10.3).
pub trait EventPublisher: Send + Sync {
    fn publish(&self, tenant: TenantId, event: &Event) -> impl Future<Output = ()> + Send;
}

/// Mem-publish `authz_changed` ke kanal staf dan internal; dipanggil setelah commit perubahan
/// yang menaikkan `authz_epoch`.
pub async fn publish_authz_changed<P: EventPublisher>(publisher: &P, tenant: TenantId) {
    for audience in [AuthzAudience::Staff, AuthzAudience::Internal] {
        publisher
            .publish(tenant, &Event::AuthzChanged(audience))
            .await;
    }
}

/// Pesan yang diterima dari sebuah kanal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BusMessage {
    pub channel: String,
    pub payload: String,
}

/// Isi aliran [`BusReceiver`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BusEvent {
    Message(BusMessage),
    /// Sambungan subscriber putus: event yang terbit sampai langganannya pulih hilang (Q-163).
    Disconnected,
}

/// Langganan kanal satu node (BE §11.2). Adapter mengingat kanal yang diminta dan berlangganan ulang
/// setelah koneksinya pulih (ADR-0007 butir 2).
pub trait TopicBus: Send + Sync {
    fn subscribe(&self, channel: &str) -> impl Future<Output = Result<(), PortError>> + Send;

    fn unsubscribe(&self, channel: &str) -> impl Future<Output = Result<(), PortError>> + Send;
}

/// Aliran pesan kanal yang dilanggani [`TopicBus`]. Pesan yang hilang di adapter dicatat adapter.
pub trait BusReceiver: Send {
    /// `None` bila subscriber berhenti.
    fn recv(&mut self) -> impl Future<Output = Option<BusEvent>> + Send;
}

/// Pemilik tiket WebSocket: `{uid, sid}` (BE §11.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TicketHolder {
    pub user: UserId,
    pub session: SessionId,
}

/// Tiket WebSocket sekali pakai (BE §11.1, Q-087), per tenant.
pub trait WsTickets: Send + Sync {
    /// Tiket acak 256-bit (64 karakter hex), berlaku [`WS_TICKET_TTL`].
    fn issue(
        &self,
        tenant: TenantId,
        holder: TicketHolder,
    ) -> impl Future<Output = Result<String, PortError>> + Send;

    /// Mengambil dan menghapus tiket. `None` bila tidak ada, kedaluwarsa, atau sudah dipakai.
    fn take(
        &self,
        tenant: TenantId,
        ticket: &str,
    ) -> impl Future<Output = Result<Option<TicketHolder>, PortError>> + Send;
}
