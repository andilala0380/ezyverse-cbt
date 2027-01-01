//! Ekspor Laporan Pelanggaran ke Excel (PRD AUD-01, AUD-02; Q-176 opsi a).
//!
//! - **Izin** `exports:create` dan `violations:view` pada ujiannya, atau pada sesi atau ruang yang
//!   sama; ABAC-04 menolaknya saat
//!   impersonasi.
//! - **Isi** sama dengan daftarnya untuk saringan yang sama, semua halaman sekaligus.
//! - **Audit** ditulis sebelum berkas dikirim; gagal mencatat berarti tidak ada berkas.
//!
//! Teksnya berbahasa Indonesia dan sepadan dengan `frontend/src/shared/i18n/id/violations.json`.

use domain::anticheat::{IndicatorKind, ViolationKind};
use domain::audit::{Actor, AuditAction};
use domain::authz::catalog::perm;
use domain::device::{DeviceRequestKind, DeviceRequestStatus};
use domain::exam::ExamId;
use domain::participant::ParticipantStatus;
use domain::tenant::TenantTimezone;
use domain::violation_report::TimelineKind;
use serde_json::json;
use shared::error::{AppError, DenyReason};
use time::{Month, OffsetDateTime, PrimitiveDateTime, UtcOffset};

use super::{TimelineInput, query};
use crate::exams;
use crate::master::Fields;
use crate::ports::audit::{AuditEntry, AuditLog};
use crate::ports::authz::{Authorizer, Principal};
use crate::ports::exams::ExamStore;
use crate::ports::sheets::{MAX_SHEET_ROWS, SheetCell, SheetTable, SheetWriter};
use crate::ports::violation_report::{
    Mark, TimelineActor, TimelineDetail, TimelineEntry, TimelineQuery, ViolationReportStore,
};

const SHEET: &str = "Laporan Pelanggaran";
const COLUMNS: &[(&str, u8)] = &[
    ("No", 6),
    ("Waktu", 20),
    ("Nama Peserta", 32),
    ("NISN", 14),
    ("Kelas", 12),
    ("Jenis", 22),
    ("Keterangan", 60),
    ("Oleh", 28),
    ("Status", 50),
];
/// Judul, waktu cetak, baris kosong, dan kepala kolom.
const HEAD_ROWS: u32 = 4;
const MAX_ENTRIES: u32 = MAX_SHEET_ROWS - HEAD_ROWS;

/// Saringan ekspor, belum divalidasi; artinya sama dengan [`TimelineInput`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ExportInput {
    pub kind: Option<String>,
    pub class_id: Option<String>,
    pub student_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExportedReport {
    /// Hanya huruf dan angka ASCII, `_`, dan `.`.
    pub file_name: String,
    pub bytes: Vec<u8>,
}

/// Jam dinding di zona `zone`.
fn local(at: OffsetDateTime, zone: TenantTimezone) -> PrimitiveDateTime {
    let at = at.to_offset(UtcOffset::UTC) + zone.utc_offset();
    PrimitiveDateTime::new(at.date(), at.time())
}

/// Mis. "31 Des 2026 08.15".
fn moment(at: OffsetDateTime, zone: TenantTimezone) -> String {
    let at = local(at, zone);
    let month = match at.month() {
        Month::January => "Jan",
        Month::February => "Feb",
        Month::March => "Mar",
        Month::April => "Apr",
        Month::May => "Mei",
        Month::June => "Jun",
        Month::July => "Jul",
        Month::August => "Agu",
        Month::September => "Sep",
        Month::October => "Okt",
        Month::November => "Nov",
        Month::December => "Des",
    };
    format!(
        "{} {month} {} {:02}.{:02}",
        at.day(),
        at.year(),
        at.hour(),
        at.minute()
    )
}

fn kind_text(detail: &TimelineDetail) -> &'static str {
    match detail {
        TimelineDetail::Violation { .. } => "Pelanggaran",
        TimelineDetail::FocusIndicator { .. } => "Indikasi Fokus",
        TimelineDetail::Warning { .. } => "Teguran Pengawas",
        TimelineDetail::ForceSubmit { .. } => "Paksa Kumpul",
        TimelineDetail::TimeExtension { .. } => "Tambah Waktu",
        TimelineDetail::DeviceRequest { .. } => "Perangkat",
    }
}

/// `text`, diikuti `extra` bila ada.
fn with(text: String, separator: &str, extra: Option<&str>) -> String {
    match extra {
        Some(extra) => format!("{text}{separator}{extra}"),
        None => text,
    }
}

fn description(detail: &TimelineDetail) -> String {
    match detail {
        TimelineDetail::Violation { kind, .. } => match kind {
            ViolationKind::FullscreenExit => "Keluar dari layar penuh",
            ViolationKind::TabHidden => "Berpindah tab atau aplikasi",
            ViolationKind::WindowBlur => "Meninggalkan jendela ujian",
        }
        .to_owned(),
        TimelineDetail::FocusIndicator { kind, .. } => match kind {
            IndicatorKind::FocusApiSpoofed => "Deteksi fokus di browser diubah",
            IndicatorKind::FocusLostWithoutBlur => "Fokus hilang tanpa tanda dari browser",
            IndicatorKind::RenderStalled => "Tampilan ujian sempat berhenti",
        }
        .to_owned(),
        TimelineDetail::Warning { message, .. } => message.clone(),
        TimelineDetail::ForceSubmit {
            previous_status,
            reason,
        } => {
            // Alasan hanya ditulis sistem, dan satu-satunya adalah `time_over`.
            let text = if reason.is_some() {
                "Dikumpulkan otomatis karena waktu habis"
            } else {
                "Ujian dikumpulkan paksa"
            };
            let blocked = *previous_status == ParticipantStatus::Diblokir;
            with(text.to_owned(), " ", blocked.then_some("(saat diblokir)"))
        }
        TimelineDetail::TimeExtension {
            minutes,
            reason,
            session_slot_name,
        } => with(
            with(
                format!("+{minutes} menit"),
                " untuk semua peserta ",
                session_slot_name.as_deref(),
            ),
            ": ",
            reason.as_deref(),
        ),
        TimelineDetail::DeviceRequest {
            kind,
            device_label,
            previous_device_label,
            ..
        } => {
            let text = match kind {
                DeviceRequestKind::DeviceChange => "Pindah perangkat",
                DeviceRequestKind::LoginReset => "Reset login",
            };
            let devices: Vec<&str> = [previous_device_label, device_label]
                .into_iter()
                .filter_map(|label| label.as_deref())
                .collect();
            let devices = (!devices.is_empty()).then(|| devices.join(" → "));
            with(text.to_owned(), ": ", devices.as_deref())
        }
    }
}

fn marked(text: &str, mark: &Mark, zone: TenantTimezone) -> String {
    format!("{text} oleh {} ({})", mark.by_name, moment(mark.at, zone))
}

fn status(detail: &TimelineDetail, zone: TenantTimezone) -> Option<String> {
    match detail {
        TimelineDetail::Violation {
            unblocked,
            resolved,
            ..
        } => {
            let marks: Vec<String> = [("Blokir dibuka", unblocked), ("Dibuka kembali", resolved)]
                .into_iter()
                .filter_map(|(text, mark)| Some(marked(text, mark.as_ref()?, zone)))
                .collect();
            (!marks.is_empty()).then(|| marks.join("; "))
        }
        TimelineDetail::FocusIndicator { .. } => Some("Indikasi, bukan strike".to_owned()),
        TimelineDetail::Warning {
            acknowledged_at, ..
        } => Some(match acknowledged_at {
            Some(at) => format!("Dibaca peserta ({})", moment(*at, zone)),
            None => "Belum dikonfirmasi peserta".to_owned(),
        }),
        TimelineDetail::ForceSubmit { .. } | TimelineDetail::TimeExtension { .. } => None,
        TimelineDetail::DeviceRequest {
            status,
            reason,
            decided_at,
            used_at,
            ..
        } => {
            let (text, at) = match (status, used_at) {
                (_, Some(at)) => ("Dipakai", Some(at)),
                (DeviceRequestStatus::Pending, None) => ("Menunggu keputusan", None),
                (DeviceRequestStatus::Approved, None) => ("Disetujui", decided_at.as_ref()),
                (DeviceRequestStatus::Rejected, None) => ("Ditolak", decided_at.as_ref()),
            };
            let text = match at {
                Some(at) => format!("{text} ({})", moment(*at, zone)),
                None => text.to_owned(),
            };
            Some(with(text, ": ", reason.as_deref()))
        }
    }
}

fn row(number: u32, entry: &TimelineEntry, zone: TenantTimezone) -> Vec<SheetCell> {
    let text = |text: Option<String>| text.map_or(SheetCell::Empty, SheetCell::Text);
    let student = entry.student.as_ref();
    vec![
        SheetCell::Number(number),
        SheetCell::DateTime(local(entry.at, zone)),
        SheetCell::Text(student.map_or_else(
            || "Semua peserta sesi".to_owned(),
            |student| student.name.clone(),
        )),
        text(student.and_then(|student| student.nisn.clone())),
        text(student.map(|student| student.class_name.clone())),
        SheetCell::Text(kind_text(&entry.detail).to_owned()),
        SheetCell::Text(description(&entry.detail)),
        text(entry.actor.as_ref().map(|actor| match actor {
            TimelineActor::Staff { name } => name.clone(),
            TimelineActor::System => "Sistem".to_owned(),
        })),
        text(status(&entry.detail, zone)),
    ]
}

fn table(
    title: &str,
    entries: &[TimelineEntry],
    zone: TenantTimezone,
    now: OffsetDateTime,
) -> SheetTable {
    SheetTable {
        name: SHEET,
        heading: vec![
            format!("LAPORAN PELANGGARAN UJIAN - {}", title.to_uppercase()),
            format!("Dicetak: {}", moment(now, zone)),
        ],
        columns: COLUMNS,
        rows: (1..)
            .zip(entries)
            .map(|(number, entry)| row(number, entry, zone))
            .collect(),
    }
}

/// Mis. "Laporan_Pelanggaran_PAS_Matematika.xlsx".
fn file_name(title: &str) -> String {
    let words: Vec<&str> = title
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect();
    let title = if words.is_empty() {
        "Ujian".to_owned()
    } else {
        words.join("_")
    };
    format!("Laporan_Pelanggaran_{title}.xlsx")
}

fn audit(who: &Principal, exam: ExamId, query: &TimelineQuery, rows: usize) -> AuditEntry {
    let mut entry = AuditEntry::new(
        Actor::User(who.user),
        AuditAction::ExportsCreate,
        Some(who.client_ip),
    );
    entry.resource_type = Some(exams::ENTITY.to_owned());
    entry.resource_id = Some(exam.to_string());
    let kinds: Vec<_> = query.kinds.iter().map(TimelineKind::as_str).collect();
    entry
        .details
        .insert("report".to_owned(), json!("violations"));
    entry.details.insert("kinds".to_owned(), json!(kinds));
    if let Some(class) = query.class {
        entry
            .details
            .insert("class_id".to_owned(), json!(class.to_string()));
    }
    if let Some(student) = query.student {
        entry
            .details
            .insert("student_id".to_owned(), json!(student.to_string()));
    }
    entry.details.insert("rows".to_owned(), json!(rows));
    entry
}

/// Ekspor Laporan Pelanggaran bagi staf.
#[derive(Clone)]
pub struct ExportViolationReport<E, R, A, W, L> {
    exams: E,
    report: R,
    authorizer: A,
    sheets: W,
    audit: L,
}

impl<E, R, A, W, L> ExportViolationReport<E, R, A, W, L>
where
    E: ExamStore,
    R: ViolationReportStore,
    A: Authorizer,
    W: SheetWriter,
    L: AuditLog,
{
    pub fn new(exams: E, report: R, authorizer: A, sheets: W, audit: L) -> Self {
        Self {
            exams,
            report,
            authorizer,
            sheets,
            audit,
        }
    }

    pub async fn execute(
        &self,
        who: &Principal,
        exam: ExamId,
        input: ExportInput,
        zone: TenantTimezone,
        now: OffsetDateTime,
    ) -> Result<ExportedReport, AppError> {
        let found = self
            .exams
            .find(who.tenant, exam)
            .await?
            .ok_or_else(|| AppError::not_found(exams::ENTITY))?;
        let found_ref = exams::exam_ref(&found);
        let exported = self
            .authorizer
            .exam_coverage(who, perm::EXPORTS_CREATE, &found_ref)
            .await?;
        let coverage = self
            .authorizer
            .exam_coverage(who, perm::VIOLATIONS_VIEW, &found_ref)
            .await?
            .intersection(exported)
            .ok_or_else(|| AppError::Forbidden {
                reason: DenyReason::Forbidden,
                details: json!({ "permission": perm::EXPORTS_CREATE.key }),
            })?;
        let (filter, _) = query(&TimelineInput {
            kind: input.kind,
            class_id: input.class_id,
            student_id: input.student_id,
            ..TimelineInput::default()
        })?;
        let filter = TimelineQuery {
            fetch: MAX_ENTRIES + 1,
            ..filter
        };
        let entries = self
            .report
            .timeline(who.tenant, exam, &coverage, &filter)
            .await?;
        if entries.len() > MAX_ENTRIES as usize {
            let mut fields = Fields::default();
            fields.push("kind", "too_large");
            fields.finish()?;
        }
        let bytes = self
            .sheets
            .write(table(&found.body.title, &entries, zone, now))
            .await
            .map_err(AppError::internal)?;
        self.audit
            .record(who.tenant, &audit(who, exam, &filter, entries.len()))
            .await
            .map_err(AppError::internal)?;
        Ok(ExportedReport {
            file_name: file_name(&found.body.title),
            bytes,
        })
    }
}

#[cfg(test)]
mod tests {
    use domain::student::StudentId;
    use uuid::Uuid;

    use super::*;
    use crate::ports::violation_report::TimelineStudent;

    const ZONE: TenantTimezone = TenantTimezone::Wit;

    /// 31 Des 2026 23.30.05 UTC; di WIT sudah 1 Jan 2027 08.30.
    fn at() -> OffsetDateTime {
        OffsetDateTime::from_unix_timestamp(1_798_759_805).expect("at")
    }

    fn mark(name: &str) -> Mark {
        Mark {
            at: at(),
            by_name: name.to_owned(),
        }
    }

    fn some(text: &str) -> Option<String> {
        Some(text.to_owned())
    }

    fn entry(student: bool, actor: Option<TimelineActor>, detail: TimelineDetail) -> TimelineEntry {
        TimelineEntry {
            id: Uuid::nil(),
            at: at(),
            student: student.then(|| TimelineStudent {
                id: StudentId::from_uuid(Uuid::nil()),
                name: "=SUM(A1)".to_owned(),
                nisn: some("0012345678"),
                class_name: "X-1".to_owned(),
            }),
            actor,
            detail,
        }
    }

    fn device(
        status: DeviceRequestStatus,
        used_at: Option<OffsetDateTime>,
        reason: Option<String>,
    ) -> TimelineDetail {
        TimelineDetail::DeviceRequest {
            kind: DeviceRequestKind::DeviceChange,
            status,
            device_label: some("Chrome · HP"),
            previous_device_label: some("Chrome · Laptop"),
            reason,
            decided_at: (status != DeviceRequestStatus::Pending).then(at),
            used_at,
        }
    }

    #[test]
    fn baris_memakai_jam_dinding_sekolah_dan_kolom_lengkap() {
        let staff = TimelineActor::Staff {
            name: "Bu Rina".to_owned(),
        };
        let entries = [
            entry(
                true,
                None,
                TimelineDetail::Violation {
                    kind: ViolationKind::TabHidden,
                    occurred_at: at(),
                    unblocked: Some(mark("Pak Budi")),
                    resolved: Some(mark("Bu Rina")),
                },
            ),
            entry(
                false,
                Some(staff),
                TimelineDetail::TimeExtension {
                    minutes: 10,
                    reason: some("Listrik padam"),
                    session_slot_name: some("Sesi 1"),
                },
            ),
        ];
        let table = table("PAS Matematika", &entries, ZONE, at());
        assert_eq!(
            table.heading,
            [
                "LAPORAN PELANGGARAN UJIAN - PAS MATEMATIKA",
                "Dicetak: 1 Jan 2027 08.30"
            ]
        );
        let text = |text: &str| SheetCell::Text(text.to_owned());
        let when = SheetCell::DateTime(local(at(), ZONE));
        assert_eq!(
            when,
            SheetCell::DateTime(PrimitiveDateTime::new(
                time::Date::from_calendar_date(2027, Month::January, 1).expect("tanggal"),
                time::Time::from_hms(8, 30, 5).expect("jam"),
            ))
        );
        assert_eq!(
            table.rows,
            [
                vec![
                    SheetCell::Number(1),
                    when.clone(),
                    text("=SUM(A1)"),
                    text("0012345678"),
                    text("X-1"),
                    text("Pelanggaran"),
                    text("Berpindah tab atau aplikasi"),
                    SheetCell::Empty,
                    text(
                        "Blokir dibuka oleh Pak Budi (1 Jan 2027 08.30); \
                         Dibuka kembali oleh Bu Rina (1 Jan 2027 08.30)"
                    ),
                ],
                vec![
                    SheetCell::Number(2),
                    when,
                    text("Semua peserta sesi"),
                    SheetCell::Empty,
                    SheetCell::Empty,
                    text("Tambah Waktu"),
                    text("+10 menit untuk semua peserta Sesi 1: Listrik padam"),
                    text("Bu Rina"),
                    SheetCell::Empty,
                ],
            ]
        );
        assert!(table.rows.iter().all(|row| row.len() == COLUMNS.len()));
    }

    #[test]
    fn keterangan_dan_status_tiap_jenis() {
        let force = |previous_status, reason| TimelineDetail::ForceSubmit {
            previous_status,
            reason,
        };
        let warning = |acknowledged_at| TimelineDetail::Warning {
            message: "Fokus.".to_owned(),
            acknowledged_at,
        };
        for (detail, text, state) in [
            (
                TimelineDetail::FocusIndicator {
                    kind: IndicatorKind::RenderStalled,
                    occurred_at: at(),
                },
                "Tampilan ujian sempat berhenti",
                Some("Indikasi, bukan strike"),
            ),
            (warning(None), "Fokus.", Some("Belum dikonfirmasi peserta")),
            (
                warning(Some(at())),
                "Fokus.",
                Some("Dibaca peserta (1 Jan 2027 08.30)"),
            ),
            (
                force(ParticipantStatus::Diblokir, None),
                "Ujian dikumpulkan paksa (saat diblokir)",
                None,
            ),
            (
                force(ParticipantStatus::Berlangsung, some("time_over")),
                "Dikumpulkan otomatis karena waktu habis",
                None,
            ),
            (
                TimelineDetail::TimeExtension {
                    minutes: 5,
                    reason: None,
                    session_slot_name: None,
                },
                "+5 menit",
                None,
            ),
            (
                device(DeviceRequestStatus::Pending, None, None),
                "Pindah perangkat: Chrome · Laptop → Chrome · HP",
                Some("Menunggu keputusan"),
            ),
            (
                device(DeviceRequestStatus::Approved, None, None),
                "Pindah perangkat: Chrome · Laptop → Chrome · HP",
                Some("Disetujui (1 Jan 2027 08.30)"),
            ),
            (
                device(DeviceRequestStatus::Approved, Some(at()), None),
                "Pindah perangkat: Chrome · Laptop → Chrome · HP",
                Some("Dipakai (1 Jan 2027 08.30)"),
            ),
            (
                device(DeviceRequestStatus::Rejected, None, some("Bukan siswa ini")),
                "Pindah perangkat: Chrome · Laptop → Chrome · HP",
                Some("Ditolak (1 Jan 2027 08.30): Bukan siswa ini"),
            ),
        ] {
            assert_eq!(description(&detail), text);
            assert_eq!(status(&detail, ZONE).as_deref(), state, "{text}");
        }
    }

    #[test]
    fn nama_berkas_aman_untuk_header() {
        for (title, name) in [
            (
                "PAS Matematika (X-1)",
                "Laporan_Pelanggaran_PAS_Matematika_X_1.xlsx",
            ),
            ("\"; x=../é", "Laporan_Pelanggaran_x.xlsx"),
            ("数学", "Laporan_Pelanggaran_Ujian.xlsx"),
        ] {
            assert_eq!(file_name(title), name);
        }
    }
}
