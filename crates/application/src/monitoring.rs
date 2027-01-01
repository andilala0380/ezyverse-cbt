//! Daftar peserta Live Monitoring (PRD PRC-01, 9; BE §13.2; Q-161 opsi a, ADR-0025).
//!
//! - **Izin** `exams:monitor` pada ujian, sama dengan langganan kanal `exam:{eid}:staff`.
//! - **Ringkasan** dihitung dari daftar yang sama, sebelum saringan status, sehingga angka tiap
//!   status selalu sama dengan jumlah baris saat status itu dipilih.
//! - **Dragonfly tidak tersedia:** daftar tetap dikirim tanpa presence (PRD 7.4).

use domain::authz::catalog::perm;
use domain::exam::ExamId;
use domain::master::ClassId;
use domain::participant::{MonitorStatus, ParticipantStatus};
use shared::error::AppError;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::exams;
use crate::master::Fields;
use crate::master::students::{MAX_SEARCH_CHARS, given};
use crate::ports::authz::{Authorizer, Principal};
use crate::ports::exams::ExamStore;
use crate::ports::monitoring::{
    MonitoringPortError, MonitoringStore, PresenceReader, RosterEntry, RosterQuery,
};

impl From<MonitoringPortError> for AppError {
    fn from(err: MonitoringPortError) -> Self {
        AppError::internal(err)
    }
}

/// Saringan daftar, belum divalidasi.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ListParticipantsInput {
    pub status: Option<String>,
    pub class_id: Option<String>,
    pub q: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MonitoredParticipant {
    pub entry: RosterEntry,
    pub status: MonitorStatus,
    /// `None` bila presence tidak bisa dibaca.
    pub online: Option<bool>,
    /// Tenggat yang sama dengan layar siswa; hanya selama `berlangsung` atau `diblokir`.
    pub deadline: Option<OffsetDateTime>,
}

impl MonitoredParticipant {
    fn new(entry: RosterEntry, online: Option<bool>) -> Self {
        let running = matches!(
            entry.status,
            ParticipantStatus::Berlangsung | ParticipantStatus::Diblokir
        );
        let deadline = match (entry.started_at, &entry.time) {
            (Some(started_at), Some(time)) if running => Some(time.deadline(started_at)),
            _ => None,
        };
        Self {
            status: MonitorStatus::of(entry.status, online == Some(true)),
            entry,
            online,
            deadline,
        }
    }
}

/// Jumlah peserta per status (enam kartu PRC-01).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct StatusSummary {
    pub total: usize,
    pub terjadwal: usize,
    pub sudah_login: usize,
    pub berlangsung: usize,
    pub diblokir: usize,
    pub selesai: usize,
}

impl StatusSummary {
    fn of(participants: &[MonitoredParticipant]) -> Self {
        let mut summary = Self::default();
        for participant in participants {
            summary.total += 1;
            *match participant.status {
                MonitorStatus::Terjadwal => &mut summary.terjadwal,
                MonitorStatus::SudahLogin => &mut summary.sudah_login,
                MonitorStatus::Berlangsung => &mut summary.berlangsung,
                MonitorStatus::Diblokir => &mut summary.diblokir,
                MonitorStatus::Selesai => &mut summary.selesai,
            } += 1;
        }
        summary
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParticipantList {
    pub now: OffsetDateTime,
    pub strike_limit: i64,
    pub warning_presets: Vec<String>,
    /// `false`: siswa yang belum mulai tampil `terjadwal` karena presence tidak diketahui.
    pub presence_available: bool,
    /// `false`: hanya peserta di sesi dan ruang yang ditugaskan kepada pelaku (ADR-0036).
    pub whole_exam: bool,
    pub summary: StatusSummary,
    pub participants: Vec<MonitoredParticipant>,
}

/// Live Monitoring bagi pengawas.
#[derive(Clone)]
pub struct MonitorExam<E, M, L, A> {
    exams: E,
    roster: M,
    presence: L,
    authorizer: A,
}

impl<E, M, L, A> MonitorExam<E, M, L, A>
where
    E: ExamStore,
    M: MonitoringStore,
    L: PresenceReader,
    A: Authorizer,
{
    pub fn new(exams: E, roster: M, presence: L, authorizer: A) -> Self {
        Self {
            exams,
            roster,
            presence,
            authorizer,
        }
    }

    /// Seluruh peserta `exam` di cakupan pelaku yang lolos saringan, dengan ringkasannya.
    pub async fn participants(
        &self,
        who: &Principal,
        exam: ExamId,
        input: ListParticipantsInput,
    ) -> Result<ParticipantList, AppError> {
        let found = self
            .exams
            .find(who.tenant, exam)
            .await?
            .ok_or_else(|| AppError::not_found(exams::ENTITY))?;
        let coverage = self
            .authorizer
            .exam_coverage(who, perm::EXAMS_MONITOR, &exams::exam_ref(&found))
            .await?;
        let (query, status) = filter(&input)?;
        let roster = self
            .roster
            .roster(who.tenant, exam, &coverage, &query)
            .await?;
        let users: Vec<_> = roster.entries.iter().map(|entry| entry.user).collect();
        let online = match self.presence.online(who.tenant, &users).await {
            Ok(online) => Some(online),
            Err(error) => {
                tracing::warn!(%error, "presence tidak terbaca; daftar peserta dikirim tanpa status masuk");
                None
            }
        };
        let mut participants: Vec<_> = roster
            .entries
            .into_iter()
            .enumerate()
            .map(|(i, entry)| {
                let online = online.as_ref().map(|all| all.get(i) == Some(&true));
                MonitoredParticipant::new(entry, online)
            })
            .collect();
        let summary = StatusSummary::of(&participants);
        if let Some(status) = status {
            participants.retain(|participant| participant.status == status);
        }
        Ok(ParticipantList {
            now: roster.now,
            strike_limit: roster.strike_limit,
            warning_presets: roster.warning_presets,
            presence_available: online.is_some(),
            whole_exam: coverage.is_whole(),
            summary,
            participants,
        })
    }
}

fn filter(input: &ListParticipantsInput) -> Result<(RosterQuery, Option<MonitorStatus>), AppError> {
    let mut fields = Fields::default();
    let search = given(input.q.as_deref()).map(str::to_owned);
    if search
        .as_ref()
        .is_some_and(|q| q.chars().count() > MAX_SEARCH_CHARS)
    {
        fields.push("q", "invalid");
    }
    let class_id = given(input.class_id.as_deref()).map(Uuid::parse_str);
    if matches!(class_id, Some(Err(_))) {
        fields.push("class_id", "invalid");
    }
    let status = given(input.status.as_deref()).map(MonitorStatus::parse);
    if matches!(status, Some(Err(_))) {
        fields.push("status", "invalid");
    }
    fields.finish()?;
    let query = RosterQuery {
        class_id: class_id.and_then(Result::ok).map(ClassId::from_uuid),
        search,
    };
    Ok((query, status.and_then(Result::ok)))
}
