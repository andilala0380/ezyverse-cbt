//! Tindakan pengawas pada peserta (PRD PRC-03..08, PRC-12; ADR-0028..0031).
//!
//! - **Izin** diperiksa pada `Participant` lengkap dengan sesi, ruang, dan kelasnya, sehingga
//!   penugasan bercakupan berlaku. Peserta dari ujian lain dijawab `not_found` (`participant`).
//! - **Peringatkan:** pesan 1–300 karakter setelah dipangkas; hanya untuk peserta yang layar
//!   ujiannya masih terbuka, selain itu `invalid_transition` dengan `details.status`. Event dikirim
//!   sesudah commit; siswa yang sedang terputus menerimanya lewat `state`.
//! - **Tambah Waktu:** 1–120 menit per tindakan untuk satu peserta yang belum `selesai`, atau untuk
//!   semua siswa di sesi yang sedang berjalan. Izin untuk semua diperiksa pada `Exam`, sehingga
//!   penugasan satu ruang atau sesi tidak mencakupnya. Kiriman ulang dengan kunci yang sama tidak
//!   menambah lagi dan tidak mengirim event lagi.
//! - **Buka Blokir** hanya dari `diblokir` dan tidak memeriksa sisa waktu. **Buka Kembali** hanya
//!   dari `selesai`, bersama 0–120 menit tambahan, bila sisa waktunya cukup. Keduanya menghitung
//!   strike ulang dari 0. Klik kedua ditolak statusnya, sehingga tidak perlu kunci idempoten.
//! - **Paksa Kumpul** dan **Keluarkan** hanya dari `berlangsung` atau `diblokir`. Keluarkan ikut
//!   mencabut semua sesi siswanya.
//! - **Tindakan massal** (*Buka Semua Blokir*, *Paksa Kumpul* massal; Q-170) memakai izin dan aturan
//!   satuannya untuk tiap peserta yang dipilih. Yang tidak dapat ditindak dilaporkan dengan
//!   alasannya tanpa membatalkan yang lain. Kiriman ulang dengan kunci yang sama mendapat hasil
//!   pertama dan tidak mengirim event lagi.

use std::collections::BTreeSet;

use domain::authz::catalog::perm;
use domain::exam::ExamId;
use domain::exam_time::{EXTENSION_MAX_MINUTES, EXTENSION_REASON_MAX_CHARS};
use domain::participant::{BulkAction, BulkSkip, MonitorStatus, ParticipantId, ParticipantStatus};
use domain::warning::WARNING_MAX_CHARS;
use serde_json::json;
use shared::error::{AppError, ConflictCode, DenyReason};
use shared::pagination::MAX_LIMIT;
use uuid::Uuid;

use crate::exams;
use crate::master::Fields;
use crate::ports::authz::{Action, Authorizer, ParticipantRef, Principal, Resource, Target};
use crate::ports::exams::{Exam, ExamStore};
use crate::ports::job_runs::IdempotentRequest;
use crate::ports::participants::TransitionOutcome;
use crate::ports::proctoring::{
    BulkDone, BulkOutcome, BulkRequest, ExtendOutcome, Extended, ExtensionTarget, KickOutcome,
    KickedSessions, NewExtension, NewWarning, ProctorPortError, ProctorStore, ProctoredParticipant,
    ReopenOutcome, Reopening, SentWarning, WarnOutcome,
};
use crate::ports::realtime::{Event, EventPublisher};
use crate::student_exams::not_running;
use crate::upload_job::request_hash;

/// Nama entitas di `details.entity`.
const ENTITY: &str = "participant";

/// Rute yang ikut di-hash bersama isinya (`request_hash`, ADR-0011).
const EXTEND_ROUTE: &str = "POST /api/v1/admin/exams/{id}/extend-time";

const fn bulk_route(action: BulkAction) -> &'static str {
    match action {
        BulkAction::Unblock => "POST /api/v1/admin/exams/{id}/participants/unblock-all",
        BulkAction::ForceSubmit => "POST /api/v1/admin/exams/{id}/participants/force-submit-all",
    }
}

/// Permintaan *Tambah Waktu*, belum divalidasi. Sasarannya tepat satu dari `participant` dan `all`.
#[derive(Debug, Clone, Default)]
pub struct ExtendInput {
    pub participant: Option<String>,
    pub all: bool,
    pub minutes: Option<i32>,
    pub reason: Option<String>,
}

impl ExtendInput {
    fn target(&self) -> Result<ExtensionTarget, (&'static str, &'static str)> {
        match (&self.participant, self.all) {
            (None, false) => Err(("participant_id", "required")),
            (Some(_), true) => Err(("all", "invalid")),
            (None, true) => Ok(ExtensionTarget::RunningSessions),
            (Some(text), false) => Uuid::parse_str(text.trim())
                .map(|id| ExtensionTarget::Participant(ParticipantId::from_uuid(id)))
                .map_err(|_| ("participant_id", "invalid")),
        }
    }
}

fn hash(extension: &NewExtension) -> [u8; 32] {
    let participant = match extension.target {
        ExtensionTarget::Participant(id) => Some(id.to_string()),
        ExtensionTarget::RunningSessions => None,
    };
    let body = json!([
        extension.exam.to_string(),
        participant,
        extension.minutes,
        extension.reason
    ]);
    request_hash(EXTEND_ROUTE, body.to_string().as_bytes())
}

impl From<ProctorPortError> for AppError {
    fn from(err: ProctorPortError) -> Self {
        AppError::internal(err)
    }
}

fn conflict(code: ConflictCode) -> AppError {
    AppError::Conflict {
        code,
        details: json!({}),
    }
}

fn extension(
    exam: ExamId,
    target: Result<ExtensionTarget, (&'static str, &'static str)>,
    input: &ExtendInput,
) -> Result<NewExtension, AppError> {
    let mut fields = Fields::default();
    if let Err((field, code)) = target {
        fields.push(field, code);
    }
    match input.minutes {
        None => fields.push("minutes", "required"),
        Some(minutes) if !(1..=EXTENSION_MAX_MINUTES).contains(&minutes) => {
            fields.push("minutes", "invalid");
        }
        Some(_) => {}
    }
    let reason = input
        .reason
        .as_deref()
        .map(str::trim)
        .filter(|reason| !reason.is_empty());
    if reason.is_some_and(|reason| reason.chars().count() > EXTENSION_REASON_MAX_CHARS) {
        fields.push("reason", "invalid");
    }
    fields.finish()?;
    let (Ok(target), Some(minutes)) = (target, input.minutes) else {
        return Err(AppError::internal(
            "tambah waktu tidak lengkap setelah validasi",
        ));
    };
    Ok(NewExtension {
        exam,
        target,
        minutes,
        reason: reason.map(str::to_owned),
    })
}

/// Peserta yang dipilih, tanpa ganda dan urut ID: pilihan yang sama selalu ber-hash sama.
fn selected(texts: &[String]) -> Result<BTreeSet<ParticipantId>, AppError> {
    let ids: Option<BTreeSet<_>> = texts
        .iter()
        .map(|text| Uuid::parse_str(text.trim()).ok())
        .map(|id| id.map(ParticipantId::from_uuid))
        .collect();
    let most = usize::try_from(MAX_LIMIT).unwrap_or(usize::MAX);
    let mut fields = Fields::default();
    match ids {
        Some(ids) if (1..=most).contains(&ids.len()) => return Ok(ids),
        Some(ids) if ids.is_empty() => fields.push("participant_ids", "required"),
        _ => fields.push("participant_ids", "invalid"),
    }
    fields.finish()?;
    Err(AppError::internal("pilihan peserta lolos tanpa isi"))
}

#[derive(Clone)]
pub struct ProctorParticipants<E, S, X, P, A> {
    exams: E,
    store: S,
    sessions: X,
    publisher: P,
    authorizer: A,
}

impl<E, S, X, P, A> ProctorParticipants<E, S, X, P, A>
where
    E: ExamStore,
    S: ProctorStore,
    X: KickedSessions,
    P: EventPublisher,
    A: Authorizer,
{
    pub fn new(exams: E, store: S, sessions: X, publisher: P, authorizer: A) -> Self {
        Self {
            exams,
            store,
            sessions,
            publisher,
            authorizer,
        }
    }

    async fn exam(&self, who: &Principal, exam: ExamId) -> Result<Exam, AppError> {
        self.exams
            .find(who.tenant, exam)
            .await?
            .ok_or_else(|| AppError::not_found(exams::ENTITY))
    }

    /// Peserta `participant` di `exam` bila pelaku boleh `action` atasnya.
    async fn permit(
        &self,
        who: &Principal,
        exam: ExamId,
        participant: ParticipantId,
        action: Action,
    ) -> Result<ProctoredParticipant, AppError> {
        let found = self.exam(who, exam).await?;
        let proctored = self
            .store
            .participants(who.tenant, exam, &[participant])
            .await?
            .remove(&participant)
            .ok_or_else(|| AppError::not_found(ENTITY))?;
        self.authorize(who, &found, participant, &proctored, action)
            .await?;
        Ok(proctored)
    }

    async fn authorize(
        &self,
        who: &Principal,
        exam: &Exam,
        participant: ParticipantId,
        proctored: &ProctoredParticipant,
        action: Action,
    ) -> Result<(), AppError> {
        let resource = Resource {
            tenant: who.tenant,
            target: Target::Participant(ParticipantRef {
                id: participant.as_uuid(),
                exam: exams::exam_ref(exam),
                session_slot_id: proctored.session_slot,
                room_id: proctored.room,
                class_id: Some(proctored.class),
            }),
        };
        self.authorizer.authorize(who, action, &resource).await
    }

    /// *Peringatkan* (PRC-03).
    pub async fn warn(
        &self,
        who: &Principal,
        exam: ExamId,
        participant: ParticipantId,
        message: &str,
    ) -> Result<SentWarning, AppError> {
        let proctored = self
            .permit(who, exam, participant, perm::PARTICIPANTS_WARN)
            .await?;
        let message = message.trim();
        let mut fields = Fields::default();
        match message.chars().count() {
            0 => fields.push("message", "required"),
            count if count > WARNING_MAX_CHARS => fields.push("message", "invalid"),
            _ => {}
        }
        fields.finish()?;
        let warning = NewWarning {
            exam,
            participant,
            message: message.to_owned(),
            by: who.user,
        };
        let sent = match self.store.warn(who.tenant, &warning).await? {
            WarnOutcome::Sent(sent) => sent,
            WarnOutcome::Invalid { from } => return Err(not_running(from)),
            WarnOutcome::NotFound => return Err(AppError::not_found(ENTITY)),
        };
        let event = Event::ProctorWarning {
            user: proctored.user,
            exam,
            id: sent.id,
            message: warning.message,
            sent_at: sent.sent_at,
        };
        self.publisher.publish(who.tenant, &event).await;
        Ok(sent)
    }

    /// *Tambah Waktu* (PRC-04).
    pub async fn extend(
        &self,
        who: &Principal,
        exam: ExamId,
        key: Uuid,
        input: &ExtendInput,
    ) -> Result<Extended, AppError> {
        let action = perm::PARTICIPANTS_EXTEND_TIME;
        let target = input.target();
        let user = if let Ok(ExtensionTarget::Participant(participant)) = target {
            Some(self.permit(who, exam, participant, action).await?.user)
        } else {
            let resource = Resource {
                tenant: who.tenant,
                target: Target::Exam(exams::exam_ref(&self.exam(who, exam).await?)),
            };
            self.authorizer.authorize(who, action, &resource).await?;
            None
        };
        let extension = extension(exam, target, input)?;
        let request = IdempotentRequest {
            key,
            user: who.user,
            route: EXTEND_ROUTE,
            request_hash: hash(&extension),
        };
        let extended = match self.store.extend(who.tenant, &extension, &request).await? {
            ExtendOutcome::Extended(extended) => extended,
            ExtendOutcome::Replayed(extended) => return Ok(extended),
            ExtendOutcome::KeyConflict => {
                return Err(conflict(ConflictCode::IdempotencyConflict));
            }
            ExtendOutcome::Invalid { from } => return Err(not_running(from)),
            ExtendOutcome::NotOpen => return Err(conflict(ConflictCode::ExamNotOpen)),
            ExtendOutcome::NotFound => return Err(AppError::not_found(ENTITY)),
        };
        let event = Event::TimeExtension {
            user,
            exam,
            minutes: extension.minutes,
            reason: extension.reason,
        };
        self.publisher.publish(who.tenant, &event).await;
        Ok(extended)
    }

    /// *Buka Blokir* (PRC-05).
    pub async fn unblock(
        &self,
        who: &Principal,
        exam: ExamId,
        participant: ParticipantId,
    ) -> Result<ParticipantStatus, AppError> {
        let proctored = self
            .permit(who, exam, participant, perm::PARTICIPANTS_UNBLOCK)
            .await?;
        let status = match self
            .store
            .unblock(who.tenant, exam, participant, who.user)
            .await?
        {
            TransitionOutcome::Changed { to, .. } => to,
            TransitionOutcome::Invalid { from } => return Err(not_running(from)),
            TransitionOutcome::NotFound => return Err(AppError::not_found(ENTITY)),
        };
        self.moved(who, exam, participant, &proctored, status).await;
        let event = Event::Unblocked {
            user: proctored.user,
            exam,
        };
        self.publisher.publish(who.tenant, &event).await;
        Ok(status)
    }

    /// *Paksa Kumpul* (PRC-07).
    pub async fn force_submit(
        &self,
        who: &Principal,
        exam: ExamId,
        participant: ParticipantId,
    ) -> Result<ParticipantStatus, AppError> {
        let proctored = self
            .permit(who, exam, participant, perm::PARTICIPANTS_FORCE_SUBMIT)
            .await?;
        let status = match self
            .store
            .force_submit(who.tenant, exam, participant, who.user)
            .await?
        {
            TransitionOutcome::Changed { to, .. } => to,
            TransitionOutcome::Invalid { from } => return Err(not_running(from)),
            TransitionOutcome::NotFound => return Err(AppError::not_found(ENTITY)),
        };
        self.moved(who, exam, participant, &proctored, status).await;
        let event = Event::ForceSubmitted {
            user: proctored.user,
            exam,
            time_over: false,
        };
        self.publisher.publish(who.tenant, &event).await;
        Ok(status)
    }

    /// *Buka Semua Blokir* (PRC-05) atau *Paksa Kumpul* massal (PRC-07) untuk peserta yang dipilih.
    pub async fn bulk(
        &self,
        who: &Principal,
        exam: ExamId,
        key: Uuid,
        action: BulkAction,
        participant_ids: &[String],
    ) -> Result<BulkDone, AppError> {
        let found = self.exam(who, exam).await?;
        let ids: Vec<_> = selected(participant_ids)?.into_iter().collect();
        let proctored = self.store.participants(who.tenant, exam, &ids).await?;
        let (permission, status) = match action {
            BulkAction::Unblock => (perm::PARTICIPANTS_UNBLOCK, ParticipantStatus::Berlangsung),
            BulkAction::ForceSubmit => {
                (perm::PARTICIPANTS_FORCE_SUBMIT, ParticipantStatus::Selesai)
            }
        };
        let route = bulk_route(action);
        let body = json!([
            exam.to_string(),
            ids.iter().map(ToString::to_string).collect::<Vec<_>>()
        ]);
        let request = IdempotentRequest {
            key,
            user: who.user,
            route,
            request_hash: request_hash(route, body.to_string().as_bytes()),
        };
        let mut bulk = BulkRequest {
            exam,
            action,
            participants: Vec::new(),
            skipped: Vec::new(),
        };
        for id in ids {
            let Some(one) = proctored.get(&id) else {
                bulk.skipped.push((id, BulkSkip::NotFound));
                continue;
            };
            match self.authorize(who, &found, id, one, permission).await {
                Ok(()) => bulk.participants.push(id),
                // Alasan lain (tenant ditangguhkan) berlaku untuk seluruh permintaan.
                Err(AppError::Forbidden {
                    reason: DenyReason::Forbidden,
                    ..
                }) => bulk.skipped.push((id, BulkSkip::Forbidden)),
                Err(err) => return Err(err),
            }
        }
        let done = match self.store.bulk(who.tenant, &bulk, &request).await? {
            BulkOutcome::Done(done) => done,
            BulkOutcome::Replayed(done) => return Ok(done),
            BulkOutcome::KeyConflict => {
                return Err(conflict(ConflictCode::IdempotencyConflict));
            }
        };
        for &id in &done.processed {
            let Some(one) = proctored.get(&id) else {
                continue;
            };
            self.moved(who, exam, id, one, status).await;
            let user = one.user;
            let event = match action {
                BulkAction::Unblock => Event::Unblocked { user, exam },
                BulkAction::ForceSubmit => Event::ForceSubmitted {
                    user,
                    exam,
                    time_over: false,
                },
            };
            self.publisher.publish(who.tenant, &event).await;
        }
        Ok(done)
    }

    /// *Keluarkan* (PRC-08).
    pub async fn kick(
        &self,
        who: &Principal,
        exam: ExamId,
        participant: ParticipantId,
    ) -> Result<ParticipantStatus, AppError> {
        let proctored = self
            .permit(who, exam, participant, perm::PARTICIPANTS_KICK)
            .await?;
        let user = proctored.user;
        let release = |user| self.sessions.release(who.tenant, user);
        let ended = match self
            .store
            .kick(who.tenant, exam, participant, who.user, release)
            .await?
        {
            KickOutcome::Kicked(ended) => ended,
            KickOutcome::Invalid { from } => return Err(not_running(from)),
            KickOutcome::NotFound => return Err(AppError::not_found(ENTITY)),
        };
        let status = ParticipantStatus::Terjadwal;
        self.moved(who, exam, participant, &proctored, status).await;
        // Sebelum `force_logout`: sesudahnya koneksi siswa ditutup.
        let event = Event::Kicked { user, exam };
        self.publisher.publish(who.tenant, &event).await;
        self.sessions.ended(who.tenant, user, &ended).await;
        Ok(status)
    }

    /// *Buka Kembali* mode *Lanjutkan* (PRC-06) dengan tambahan `minutes`.
    pub async fn reopen(
        &self,
        who: &Principal,
        exam: ExamId,
        participant: ParticipantId,
        minutes: i32,
    ) -> Result<ParticipantStatus, AppError> {
        let proctored = self
            .permit(who, exam, participant, perm::PARTICIPANTS_REOPEN)
            .await?;
        let mut fields = Fields::default();
        if !(0..=EXTENSION_MAX_MINUTES).contains(&minutes) {
            fields.push("minutes", "invalid");
        }
        fields.finish()?;
        let reopening = Reopening {
            exam,
            participant,
            minutes,
            by: who.user,
        };
        match self.store.reopen(who.tenant, &reopening).await? {
            ReopenOutcome::Reopened => {}
            ReopenOutcome::Invalid { from } => return Err(not_running(from)),
            ReopenOutcome::NoTimeLeft { needed_minutes } => {
                return Err(AppError::Conflict {
                    code: ConflictCode::NoTimeLeft,
                    details: json!({ "needed_minutes": needed_minutes }),
                });
            }
            ReopenOutcome::NotOpen => return Err(conflict(ConflictCode::ExamNotOpen)),
            ReopenOutcome::NotFound => return Err(AppError::not_found(ENTITY)),
        }
        let status = ParticipantStatus::Berlangsung;
        self.moved(who, exam, participant, &proctored, status).await;
        let user = proctored.user;
        // Jendela pengumpulannya mungkin sempat berakhir, sehingga soketnya sudah keluar dari kanal
        // ujian ini (ADR-0023).
        let mut events = vec![
            Event::ExamJoined { user, exam },
            Event::Reopened { user, exam },
        ];
        if minutes > 0 {
            events.push(Event::TimeExtension {
                user: Some(user),
                exam,
                minutes,
                reason: None,
            });
        }
        for event in &events {
            self.publisher.publish(who.tenant, event).await;
        }
        Ok(status)
    }

    /// Memberi tahu staf ujian status baru peserta.
    async fn moved(
        &self,
        who: &Principal,
        exam: ExamId,
        participant: ParticipantId,
        proctored: &ProctoredParticipant,
        status: ParticipantStatus,
    ) {
        let event = Event::ParticipantStatus {
            exam,
            participant: Some(participant),
            student: proctored.student,
            // Sesinya sudah dicabut bila `terjadwal`, jadi ia tidak sedang terhubung.
            status: MonitorStatus::of(status, false),
        };
        self.publisher.publish(who.tenant, &event).await;
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::net::{IpAddr, Ipv4Addr};
    use std::sync::Mutex;

    use domain::exam::ExamToken;
    use domain::identity::{SessionId, UserId};
    use domain::master::{ExamTypeId, SubjectId};
    use domain::question_bank::QuestionPackageId;
    use domain::student::StudentId;
    use domain::tenant::TenantId;
    use domain::warning::WarningId;
    use serde_json::json;
    use shared::error::{ConflictCode, DenyReason, ErrorCode};
    use time::OffsetDateTime;
    use uuid::Uuid;

    use super::*;
    use crate::ports::audit::AuditEntry;
    use crate::ports::authz::EffectivePermissions;
    use crate::ports::exams::{
        Exam, ExamBody, ExamPortError, ExamQuery, ExamSaved, ExamScope, NewExam,
    };

    const TENANT: TenantId = TenantId::from_uuid(Uuid::from_u128(1));
    const PROCTOR: UserId = UserId::from_uuid(Uuid::from_u128(2));
    const OWNER: UserId = UserId::from_uuid(Uuid::from_u128(3));
    const EXAM: ExamId = ExamId::from_uuid(Uuid::from_u128(4));
    const PARTICIPANT: ParticipantId = ParticipantId::from_uuid(Uuid::from_u128(5));
    /// Peserta kedua ujian itu.
    const SECOND: ParticipantId = ParticipantId::from_uuid(Uuid::from_u128(15));
    const SECOND_USER: UserId = UserId::from_uuid(Uuid::from_u128(16));
    const STUDENT_USER: UserId = UserId::from_uuid(Uuid::from_u128(6));
    const SLOT: Uuid = Uuid::from_u128(7);
    const ROOM: Uuid = Uuid::from_u128(8);
    const CLASS: Uuid = Uuid::from_u128(9);
    const WARNING: WarningId = WarningId::from_uuid(Uuid::from_u128(10));
    const KEY: Uuid = Uuid::from_u128(12);
    const STUDENT: StudentId = StudentId::from_uuid(Uuid::from_u128(13));
    const STUDENT_SESSION: SessionId = SessionId::from_uuid(Uuid::from_u128(14));
    const SENT: SentWarning = SentWarning {
        id: WARNING,
        sent_at: OffsetDateTime::UNIX_EPOCH,
    };

    fn extended() -> Extended {
        Extended {
            processed: vec![PARTICIPANT],
            finished: Vec::new(),
        }
    }

    fn one(minutes: i32) -> ExtendInput {
        ExtendInput {
            participant: Some(PARTICIPANT.to_string()),
            minutes: Some(minutes),
            ..ExtendInput::default()
        }
    }

    fn everyone(minutes: i32) -> ExtendInput {
        ExtendInput {
            all: true,
            minutes: Some(minutes),
            ..ExtendInput::default()
        }
    }

    fn who() -> Principal {
        Principal {
            tenant: TENANT,
            user: PROCTOR,
            session: SessionId::from_uuid(Uuid::from_u128(11)),
            impersonating: false,
            client_ip: IpAddr::V4(Ipv4Addr::LOCALHOST),
        }
    }

    #[derive(Default)]
    struct Fake {
        denied: bool,
        /// Di luar cakupan penugasan.
        out_of_scope: Option<ParticipantId>,
        suspended: bool,
        bulk_outcome: Option<BulkOutcome>,
        bulks: Mutex<Vec<(BulkRequest, IdempotentRequest)>>,
        outcome: Option<WarnOutcome>,
        extend_outcome: Option<ExtendOutcome>,
        unblock_outcome: Option<TransitionOutcome>,
        reopen_outcome: Option<ReopenOutcome>,
        /// Menit Buka Kembali; `None` untuk Buka Blokir.
        resumed: Mutex<Vec<Option<i32>>>,
        kick_outcome: Option<KickOutcome>,
        /// Paksa Kumpul atau Keluarkan yang tersimpan.
        closed: Mutex<Vec<&'static str>>,
        released: Mutex<Vec<UserId>>,
        extended: Mutex<Vec<(NewExtension, IdempotentRequest)>>,
        authorized: Mutex<Vec<(&'static str, Target)>>,
        warned: Mutex<Vec<NewWarning>>,
        published: Mutex<Vec<Event>>,
    }

    impl Fake {
        async fn warn(&self, message: &str) -> Result<SentWarning, AppError> {
            self.warn_at(EXAM, PARTICIPANT, message).await
        }

        async fn warn_at(
            &self,
            exam: ExamId,
            participant: ParticipantId,
            message: &str,
        ) -> Result<SentWarning, AppError> {
            ProctorParticipants::new(self, self, self, self, self)
                .warn(&who(), exam, participant, message)
                .await
        }

        async fn extend(&self, input: &ExtendInput) -> Result<Extended, AppError> {
            ProctorParticipants::new(self, self, self, self, self)
                .extend(&who(), EXAM, KEY, input)
                .await
        }

        async fn unblock(&self) -> Result<ParticipantStatus, AppError> {
            ProctorParticipants::new(self, self, self, self, self)
                .unblock(&who(), EXAM, PARTICIPANT)
                .await
        }

        async fn force_submit(&self) -> Result<ParticipantStatus, AppError> {
            ProctorParticipants::new(self, self, self, self, self)
                .force_submit(&who(), EXAM, PARTICIPANT)
                .await
        }

        async fn kick(&self) -> Result<ParticipantStatus, AppError> {
            ProctorParticipants::new(self, self, self, self, self)
                .kick(&who(), EXAM, PARTICIPANT)
                .await
        }

        async fn reopen(&self, minutes: i32) -> Result<ParticipantStatus, AppError> {
            ProctorParticipants::new(self, self, self, self, self)
                .reopen(&who(), EXAM, PARTICIPANT, minutes)
                .await
        }

        async fn bulk(&self, action: BulkAction, ids: &[String]) -> Result<BulkDone, AppError> {
            ProctorParticipants::new(self, self, self, self, self)
                .bulk(&who(), EXAM, KEY, action, ids)
                .await
        }

        /// Tidak ada yang tercatat atau terkirim.
        fn untouched(&self) {
            assert!(self.bulks.lock().unwrap().is_empty());
            assert!(self.resumed.lock().unwrap().is_empty());
            assert!(self.closed.lock().unwrap().is_empty());
            assert!(self.released.lock().unwrap().is_empty());
            assert!(self.warned.lock().unwrap().is_empty());
            assert!(self.extended.lock().unwrap().is_empty());
            assert!(self.published.lock().unwrap().is_empty());
        }
    }

    impl ProctorStore for &Fake {
        async fn participants(
            &self,
            tenant: TenantId,
            exam: ExamId,
            participants: &[ParticipantId],
        ) -> Result<HashMap<ParticipantId, ProctoredParticipant>, ProctorPortError> {
            assert_eq!((tenant, exam), (TENANT, EXAM));
            Ok([(PARTICIPANT, STUDENT_USER), (SECOND, SECOND_USER)]
                .into_iter()
                .filter(|(id, _)| participants.contains(id))
                .map(|(id, user)| {
                    let proctored = ProctoredParticipant {
                        student: STUDENT,
                        user,
                        session_slot: Some(SLOT),
                        room: Some(ROOM),
                        class: CLASS,
                    };
                    (id, proctored)
                })
                .collect())
        }

        async fn bulk(
            &self,
            tenant: TenantId,
            bulk: &BulkRequest,
            request: &IdempotentRequest,
        ) -> Result<BulkOutcome, ProctorPortError> {
            assert_eq!(tenant, TENANT);
            self.bulks
                .lock()
                .unwrap()
                .push((bulk.clone(), request.clone()));
            Ok(self.bulk_outcome.clone().unwrap_or_else(|| {
                BulkOutcome::Done(BulkDone {
                    processed: bulk.participants.clone(),
                    skipped: bulk.skipped.clone(),
                })
            }))
        }

        async fn warn(
            &self,
            tenant: TenantId,
            warning: &NewWarning,
        ) -> Result<WarnOutcome, ProctorPortError> {
            assert_eq!(tenant, TENANT);
            let outcome = self.outcome.unwrap_or(WarnOutcome::Sent(SENT));
            if matches!(outcome, WarnOutcome::Sent(_)) {
                self.warned.lock().unwrap().push(warning.clone());
            }
            Ok(outcome)
        }

        async fn extend(
            &self,
            tenant: TenantId,
            extension: &NewExtension,
            request: &IdempotentRequest,
        ) -> Result<ExtendOutcome, ProctorPortError> {
            assert_eq!(tenant, TENANT);
            if let Some(outcome) = &self.extend_outcome {
                return Ok(outcome.clone());
            }
            self.extended
                .lock()
                .unwrap()
                .push((extension.clone(), request.clone()));
            Ok(ExtendOutcome::Extended(extended()))
        }

        async fn unblock(
            &self,
            tenant: TenantId,
            exam: ExamId,
            participant: ParticipantId,
            by: UserId,
        ) -> Result<TransitionOutcome, ProctorPortError> {
            assert_eq!(
                (tenant, exam, participant, by),
                (TENANT, EXAM, PARTICIPANT, PROCTOR)
            );
            if let Some(outcome) = self.unblock_outcome {
                return Ok(outcome);
            }
            self.resumed.lock().unwrap().push(None);
            Ok(TransitionOutcome::Changed {
                from: ParticipantStatus::Diblokir,
                to: ParticipantStatus::Berlangsung,
            })
        }

        async fn reopen(
            &self,
            tenant: TenantId,
            reopening: &Reopening,
        ) -> Result<ReopenOutcome, ProctorPortError> {
            assert_eq!(
                (tenant, reopening.exam, reopening.participant, reopening.by),
                (TENANT, EXAM, PARTICIPANT, PROCTOR)
            );
            if let Some(outcome) = self.reopen_outcome {
                return Ok(outcome);
            }
            self.resumed.lock().unwrap().push(Some(reopening.minutes));
            Ok(ReopenOutcome::Reopened)
        }

        async fn force_submit(
            &self,
            tenant: TenantId,
            exam: ExamId,
            participant: ParticipantId,
            by: UserId,
        ) -> Result<TransitionOutcome, ProctorPortError> {
            assert_eq!(
                (tenant, exam, participant, by),
                (TENANT, EXAM, PARTICIPANT, PROCTOR)
            );
            if let Some(outcome) = self.unblock_outcome {
                return Ok(outcome);
            }
            self.closed.lock().unwrap().push("force_submit");
            Ok(TransitionOutcome::Changed {
                from: ParticipantStatus::Berlangsung,
                to: ParticipantStatus::Selesai,
            })
        }

        async fn kick<F, Fut>(
            &self,
            tenant: TenantId,
            exam: ExamId,
            participant: ParticipantId,
            by: UserId,
            release: F,
        ) -> Result<KickOutcome, AppError>
        where
            F: FnOnce(UserId) -> Fut + Send,
            Fut: Future<Output = Result<(), AppError>> + Send,
        {
            assert_eq!(
                (tenant, exam, participant, by),
                (TENANT, EXAM, PARTICIPANT, PROCTOR)
            );
            if let Some(outcome) = &self.kick_outcome {
                return Ok(outcome.clone());
            }
            release(STUDENT_USER).await?;
            self.closed.lock().unwrap().push("kick");
            Ok(KickOutcome::Kicked(vec![STUDENT_SESSION]))
        }
    }

    impl KickedSessions for &Fake {
        async fn release(&self, tenant: TenantId, user: UserId) -> Result<(), AppError> {
            assert_eq!(tenant, TENANT);
            self.released.lock().unwrap().push(user);
            Ok(())
        }

        async fn ended(&self, tenant: TenantId, user: UserId, sessions: &[SessionId]) {
            for &session in sessions {
                self.publish(tenant, &Event::ForceLogout { user, session })
                    .await;
            }
        }
    }

    impl EventPublisher for &Fake {
        async fn publish(&self, tenant: TenantId, event: &Event) {
            assert_eq!(tenant, TENANT);
            self.published.lock().unwrap().push(event.clone());
        }
    }

    impl Authorizer for &Fake {
        async fn authorize(
            &self,
            _: &Principal,
            action: Action,
            resource: &Resource,
        ) -> Result<(), AppError> {
            self.authorized
                .lock()
                .unwrap()
                .push((action.key, resource.target.clone()));
            let out_of_scope = matches!(
                &resource.target,
                Target::Participant(target)
                    if self.out_of_scope.is_some_and(|id| id.as_uuid() == target.id)
            );
            let reason = if self.suspended {
                DenyReason::TenantSuspended
            } else if self.denied || out_of_scope {
                DenyReason::Forbidden
            } else {
                return Ok(());
            };
            Err(AppError::Forbidden {
                reason,
                details: json!({}),
            })
        }

        async fn effective_permissions(
            &self,
            _: &Principal,
        ) -> Result<EffectivePermissions, AppError> {
            unreachable!()
        }
    }

    impl ExamStore for &Fake {
        async fn religions(&self, _: TenantId) -> Result<Vec<String>, ExamPortError> {
            unreachable!()
        }

        async fn list(
            &self,
            _: TenantId,
            _: &ExamScope,
            _: &ExamQuery,
        ) -> Result<Vec<Exam>, ExamPortError> {
            unreachable!()
        }

        async fn find(&self, _: TenantId, id: ExamId) -> Result<Option<Exam>, ExamPortError> {
            Ok((id == EXAM).then(|| Exam {
                id,
                body: ExamBody {
                    title: "PSAT".to_owned(),
                    subject_id: SubjectId::from_uuid(Uuid::from_u128(20)),
                    exam_type_id: ExamTypeId::from_uuid(Uuid::from_u128(21)),
                    package_id: QuestionPackageId::from_uuid(Uuid::from_u128(22)),
                    duration_minutes: 60,
                    kkm: 75,
                    shuffle_questions: false,
                    shuffle_options: false,
                    show_score: false,
                    hide_token: false,
                    session_windows: Vec::new(),
                    class_ids: Vec::new(),
                    religion_filter: None,
                    late_cut: false,
                },
                token: ExamToken::from_number(1),
                question_count: 0,
                session_slot_names: Vec::new(),
                created_by: OWNER,
                created_at: OffsetDateTime::UNIX_EPOCH,
                updated_at: OffsetDateTime::UNIX_EPOCH,
            }))
        }

        async fn create(
            &self,
            _: TenantId,
            _: &NewExam,
            _: &AuditEntry,
        ) -> Result<ExamSaved, ExamPortError> {
            unreachable!()
        }

        async fn update(
            &self,
            _: TenantId,
            _: ExamId,
            _: &ExamBody,
            _: bool,
            _: &AuditEntry,
        ) -> Result<ExamSaved, ExamPortError> {
            unreachable!()
        }

        async fn delete(
            &self,
            _: TenantId,
            _: ExamId,
            _: &AuditEntry,
        ) -> Result<bool, ExamPortError> {
            unreachable!()
        }
    }

    #[tokio::test]
    async fn teguran_tercatat_dengan_pelakunya_lalu_dikirim_ke_siswanya() {
        let fake = Fake::default();
        let sent = fake.warn("  Fokus pada layar.\n").await.expect("terkirim");
        assert_eq!(sent, SENT);
        assert_eq!(
            fake.warned.lock().unwrap().as_slice(),
            &[NewWarning {
                exam: EXAM,
                participant: PARTICIPANT,
                message: "Fokus pada layar.".to_owned(),
                by: PROCTOR,
            }]
        );
        let published = fake.published.lock().unwrap();
        let [event] = published.as_slice() else {
            panic!("satu event: {published:?}");
        };
        assert_eq!(
            (event.kind(), event.topic()),
            ("proctor_warning", format!("user:{STUDENT_USER}"))
        );
        assert!(event.sequenced());
        assert_eq!(
            event.data(),
            json!({
                "id": WARNING.to_string(),
                "exam_id": EXAM.to_string(),
                "message": "Fokus pada layar.",
                "sent_at": "1970-01-01T00:00:00Z",
            })
        );
    }

    #[tokio::test]
    async fn izin_diperiksa_pada_peserta_dengan_cakupannya() {
        let mut fake = Fake::default();
        fake.warn("Fokus.").await.expect("terkirim");
        {
            let authorized = fake.authorized.lock().unwrap();
            let [(action, Target::Participant(target))] = authorized.as_slice() else {
                panic!("diperiksa pada peserta: {authorized:?}");
            };
            assert_eq!(*action, "participants:warn");
            assert_eq!(target.id, PARTICIPANT.as_uuid());
            assert_eq!((target.exam.id, target.exam.owner), (EXAM.as_uuid(), OWNER));
            assert_eq!(
                (target.session_slot_id, target.room_id, target.class_id),
                (Some(SLOT), Some(ROOM), Some(CLASS))
            );
        }
        fake = Fake {
            denied: true,
            ..Fake::default()
        };
        // Pesan yang tidak sah pun tidak dijawab lebih dulu daripada izinnya.
        let err = fake.warn("").await.expect_err("403");
        assert_eq!(err.code(), ErrorCode::Forbidden);
        fake.untouched();
    }

    #[tokio::test]
    async fn panjang_pesan_dihitung_setelah_dipangkas() {
        let longest = "é".repeat(WARNING_MAX_CHARS);
        let fake = Fake::default();
        fake.warn(&format!(" {longest} ")).await.expect("300");
        assert_eq!(fake.warned.lock().unwrap()[0].message, longest);
        for (message, code) in [
            (String::new(), "required"),
            (" \n ".to_owned(), "required"),
            (format!("{longest}x"), "invalid"),
        ] {
            let fake = Fake::default();
            let err = fake.warn(&message).await.expect_err("422");
            let AppError::Validation { fields, .. } = err else {
                panic!("harus galat validasi: {err}");
            };
            let fields: Vec<_> = fields
                .iter()
                .map(|field| (field.field.as_str(), field.code.as_str()))
                .collect();
            assert_eq!(fields, [("message", code)]);
            fake.untouched();
        }
    }

    #[tokio::test]
    async fn ujian_peserta_dan_status_yang_salah_ditolak() {
        let other = Uuid::from_u128(99);
        for (exam, participant, entity) in [
            (ExamId::from_uuid(other), PARTICIPANT, "exam"),
            (EXAM, ParticipantId::from_uuid(other), "participant"),
        ] {
            let fake = Fake::default();
            let err = fake
                .warn_at(exam, participant, "Fokus.")
                .await
                .expect_err("404");
            let AppError::NotFound { entity: missing } = err else {
                panic!("harus not_found: {err}");
            };
            assert_eq!(missing, entity);
            fake.untouched();
        }
        let fake = Fake {
            outcome: Some(WarnOutcome::Invalid {
                from: ParticipantStatus::Selesai,
            }),
            ..Fake::default()
        };
        let AppError::Conflict { code, details } = fake.warn("Fokus.").await.expect_err("409")
        else {
            panic!("harus konflik");
        };
        assert_eq!(code, ConflictCode::InvalidTransition);
        assert_eq!(details, json!({ "status": "selesai" }));
        fake.untouched();
    }

    #[tokio::test]
    async fn tambah_waktu_diperiksa_pada_sasarannya_lalu_dikirim() {
        for (input, target, topic) in [
            (
                ExtendInput {
                    reason: Some(" Listrik padam. ".to_owned()),
                    ..one(120)
                },
                ExtensionTarget::Participant(PARTICIPANT),
                format!("user:{STUDENT_USER}"),
            ),
            (
                ExtendInput {
                    reason: Some("  ".to_owned()),
                    ..everyone(1)
                },
                ExtensionTarget::RunningSessions,
                format!("exam:{EXAM}:students"),
            ),
        ] {
            let fake = Fake::default();
            assert_eq!(fake.extend(&input).await.expect("bertambah"), extended());
            let recorded = fake.extended.lock().unwrap();
            let [(extension, request)] = recorded.as_slice() else {
                panic!("satu tindakan: {recorded:?}");
            };
            let reason =
                (target != ExtensionTarget::RunningSessions).then(|| "Listrik padam.".to_owned());
            let minutes = input.minutes.unwrap();
            assert_eq!(
                *extension,
                NewExtension {
                    exam: EXAM,
                    target,
                    minutes,
                    reason: reason.clone(),
                }
            );
            assert_eq!((request.key, request.user), (KEY, PROCTOR));
            let authorized = fake.authorized.lock().unwrap();
            let [(action, on)] = authorized.as_slice() else {
                panic!("satu pemeriksaan: {authorized:?}");
            };
            assert_eq!(*action, "participants:extend_time");
            assert_eq!(
                matches!(on, Target::Participant(_)),
                target != ExtensionTarget::RunningSessions,
                "{on:?}"
            );
            let published = fake.published.lock().unwrap();
            let [event] = published.as_slice() else {
                panic!("satu event: {published:?}");
            };
            assert_eq!((event.kind(), event.topic()), ("time_extension", topic));
            assert_eq!(
                event.data(),
                json!({ "exam_id": EXAM.to_string(), "minutes": minutes, "reason": reason })
            );
        }
    }

    #[tokio::test]
    async fn tambah_waktu_ditolak_atau_diulang_tanpa_event() {
        let denied = Fake {
            denied: true,
            ..Fake::default()
        };
        for input in [one(5), everyone(5), ExtendInput::default()] {
            let err = denied.extend(&input).await.expect_err("403");
            assert_eq!(err.code(), ErrorCode::Forbidden);
        }
        denied.untouched();

        for (outcome, expected) in [
            (ExtendOutcome::Replayed(extended()), None),
            (
                ExtendOutcome::KeyConflict,
                Some(ErrorCode::IdempotencyConflict),
            ),
            (ExtendOutcome::NotOpen, Some(ErrorCode::ExamNotOpen)),
            (ExtendOutcome::NotFound, Some(ErrorCode::NotFound)),
            (
                ExtendOutcome::Invalid {
                    from: ParticipantStatus::Selesai,
                },
                Some(ErrorCode::InvalidTransition),
            ),
        ] {
            let fake = Fake {
                extend_outcome: Some(outcome),
                ..Fake::default()
            };
            let code = fake.extend(&one(5)).await.err().map(|err| err.code());
            assert_eq!(code, expected);
            fake.untouched();
        }
    }

    #[tokio::test]
    async fn buka_blokir_dan_buka_kembali_diperiksa_pada_peserta_lalu_dikirim() {
        let user = format!("user:{STUDENT_USER}");
        let staff = (
            "participant_status",
            format!("exam:{EXAM}:staff"),
            json!({
                "participant_id": PARTICIPANT.to_string(),
                "exam_id": EXAM.to_string(),
                "student_id": STUDENT.to_string(),
                "status": "berlangsung",
            }),
        );
        let joined = (
            "exam_joined",
            "internal".to_owned(),
            json!({ "user_id": STUDENT_USER.to_string(), "exam_id": EXAM.to_string() }),
        );
        let to_student = |kind| (kind, user.clone(), json!({ "exam_id": EXAM.to_string() }));
        let extension = (
            "time_extension",
            user.clone(),
            json!({ "exam_id": EXAM.to_string(), "minutes": 120, "reason": null }),
        );
        for (minutes, permission, events) in [
            (
                None,
                "participants:unblock",
                vec![staff.clone(), to_student("unblocked")],
            ),
            (
                Some(0),
                "participants:reopen",
                vec![staff.clone(), joined.clone(), to_student("reopened")],
            ),
            (
                Some(120),
                "participants:reopen",
                vec![staff.clone(), joined, to_student("reopened"), extension],
            ),
        ] {
            let fake = Fake::default();
            let status = match minutes {
                None => fake.unblock().await,
                Some(minutes) => fake.reopen(minutes).await,
            };
            assert_eq!(status.expect("dibuka"), ParticipantStatus::Berlangsung);
            assert_eq!(fake.resumed.lock().unwrap().as_slice(), [minutes]);
            let authorized = fake.authorized.lock().unwrap();
            let [(action, Target::Participant(target))] = authorized.as_slice() else {
                panic!("diperiksa pada peserta: {authorized:?}");
            };
            assert_eq!((*action, target.id), (permission, PARTICIPANT.as_uuid()));
            let published: Vec<_> = fake
                .published
                .lock()
                .unwrap()
                .iter()
                .map(|event| (event.kind(), event.topic(), event.data()))
                .collect();
            assert_eq!(published, events);
        }
    }

    #[tokio::test]
    async fn buka_blokir_dan_buka_kembali_ditolak_tanpa_event() {
        let denied = Fake {
            denied: true,
            ..Fake::default()
        };
        // Menit yang tidak sah pun tidak dijawab lebih dulu daripada izinnya.
        for result in [denied.unblock().await, denied.reopen(-1).await] {
            assert_eq!(result.expect_err("403").code(), ErrorCode::Forbidden);
        }
        denied.untouched();
        for minutes in [-1, 121] {
            let fake = Fake::default();
            let err = fake.reopen(minutes).await.expect_err("422");
            assert_eq!(err.code(), ErrorCode::ValidationFailed);
            fake.untouched();
        }
        for (outcome, code, details) in [
            (
                TransitionOutcome::Invalid {
                    from: ParticipantStatus::Berlangsung,
                },
                ErrorCode::InvalidTransition,
                json!({ "status": "berlangsung" }),
            ),
            (
                TransitionOutcome::NotFound,
                ErrorCode::NotFound,
                json!({ "entity": "participant" }),
            ),
        ] {
            let fake = Fake {
                unblock_outcome: Some(outcome),
                ..Fake::default()
            };
            let err = fake.unblock().await.expect_err("ditolak");
            assert_eq!((err.code(), err.public_details()), (code, details));
            fake.untouched();
        }
        for (outcome, code, details) in [
            (
                ReopenOutcome::Invalid {
                    from: ParticipantStatus::Diblokir,
                },
                ErrorCode::InvalidTransition,
                json!({ "status": "diblokir" }),
            ),
            (
                ReopenOutcome::NoTimeLeft { needed_minutes: 7 },
                ErrorCode::NoTimeLeft,
                json!({ "needed_minutes": 7 }),
            ),
            (ReopenOutcome::NotOpen, ErrorCode::ExamNotOpen, json!({})),
            (
                ReopenOutcome::NotFound,
                ErrorCode::NotFound,
                json!({ "entity": "participant" }),
            ),
        ] {
            let fake = Fake {
                reopen_outcome: Some(outcome),
                ..Fake::default()
            };
            let err = fake.reopen(5).await.expect_err("ditolak");
            assert_eq!((err.code(), err.public_details()), (code, details));
            fake.untouched();
        }
    }

    #[tokio::test]
    async fn paksa_kumpul_dan_keluarkan_diperiksa_pada_peserta_lalu_dikirim() {
        for (kicked, status, permission, kinds) in [
            (
                false,
                ParticipantStatus::Selesai,
                "participants:force_submit",
                vec!["participant_status", "force_submitted"],
            ),
            (
                true,
                ParticipantStatus::Terjadwal,
                "participants:kick",
                // `force_logout` menutup koneksi siswa, jadi harus terakhir.
                vec!["participant_status", "kick", "force_logout"],
            ),
        ] {
            let fake = Fake::default();
            let result = if kicked {
                fake.kick().await
            } else {
                fake.force_submit().await
            };
            assert_eq!(result.expect("berhasil"), status);
            let released = fake.released.lock().unwrap().clone();
            assert_eq!(released, if kicked { vec![STUDENT_USER] } else { vec![] });
            let authorized = fake.authorized.lock().unwrap();
            let [(action, Target::Participant(target))] = authorized.as_slice() else {
                panic!("diperiksa pada peserta: {authorized:?}");
            };
            assert_eq!((*action, target.id), (permission, PARTICIPANT.as_uuid()));
            let published = fake.published.lock().unwrap();
            let sent: Vec<_> = published.iter().map(Event::kind).collect();
            assert_eq!(sent, kinds);
            assert_eq!(published[0].topic(), format!("exam:{EXAM}:staff"));
            assert_eq!(published[0].data()["status"], status.as_str());
            assert_eq!(published[1].topic(), format!("user:{STUDENT_USER}"));
            let data = if kicked {
                json!({ "exam_id": EXAM.to_string() })
            } else {
                // Oleh pengawas, bukan sistem (Q-171).
                json!({ "exam_id": EXAM.to_string(), "reason": null })
            };
            assert_eq!(published[1].data(), data);
        }
    }

    #[tokio::test]
    async fn paksa_kumpul_dan_keluarkan_ditolak_tanpa_event() {
        let denied = Fake {
            denied: true,
            ..Fake::default()
        };
        for result in [denied.force_submit().await, denied.kick().await] {
            assert_eq!(result.expect_err("403").code(), ErrorCode::Forbidden);
        }
        denied.untouched();
        let from = ParticipantStatus::Selesai;
        for (submit, kick, code) in [
            (
                TransitionOutcome::Invalid { from },
                KickOutcome::Invalid { from },
                ErrorCode::InvalidTransition,
            ),
            (
                TransitionOutcome::NotFound,
                KickOutcome::NotFound,
                ErrorCode::NotFound,
            ),
        ] {
            let fake = Fake {
                unblock_outcome: Some(submit),
                kick_outcome: Some(kick),
                ..Fake::default()
            };
            for result in [fake.force_submit().await, fake.kick().await] {
                assert_eq!(result.expect_err("ditolak").code(), code);
            }
            fake.untouched();
        }
    }

    #[test]
    fn hash_membedakan_isi_tambah_waktu() {
        let of = |input: &ExtendInput| hash(&extension(EXAM, input.target(), input).expect("sah"));
        let base = of(&one(5));
        let trimmed = ExtendInput {
            reason: Some(" ".to_owned()),
            ..one(5)
        };
        assert_eq!(base, of(&trimmed));
        let reasoned = ExtendInput {
            reason: Some("Listrik".to_owned()),
            ..one(5)
        };
        for other in [one(6), everyone(5), reasoned] {
            assert_ne!(base, of(&other));
        }
    }

    #[tokio::test]
    async fn tindakan_massal_memakai_izin_dan_event_satuannya() {
        let unknown = ParticipantId::from_uuid(Uuid::from_u128(99));
        for (action, permission, status, to_student) in [
            (
                BulkAction::Unblock,
                "participants:unblock",
                "berlangsung",
                "unblocked",
            ),
            (
                BulkAction::ForceSubmit,
                "participants:force_submit",
                "selesai",
                "force_submitted",
            ),
        ] {
            let fake = Fake::default();
            let ids = [SECOND, unknown, PARTICIPANT, SECOND].map(|id| format!(" {id} "));
            let done = fake.bulk(action, &ids).await.expect("diproses");
            assert_eq!(
                done,
                BulkDone {
                    processed: vec![PARTICIPANT, SECOND],
                    skipped: vec![(unknown, BulkSkip::NotFound)],
                }
            );
            let authorized: Vec<_> = fake
                .authorized
                .lock()
                .unwrap()
                .iter()
                .map(|(action, target)| match target {
                    Target::Participant(target) => (*action, target.id),
                    other => panic!("diperiksa pada peserta: {other:?}"),
                })
                .collect();
            assert_eq!(
                authorized,
                [PARTICIPANT, SECOND].map(|id| (permission, id.as_uuid()))
            );
            let published: Vec<_> = fake
                .published
                .lock()
                .unwrap()
                .iter()
                .map(|event| (event.kind(), event.topic(), event.data()["status"].clone()))
                .collect();
            let staff = (
                "participant_status",
                format!("exam:{EXAM}:staff"),
                json!(status),
            );
            let student = |user| (to_student, format!("user:{user}"), json!(null));
            assert_eq!(
                published,
                [
                    staff.clone(),
                    student(STUDENT_USER),
                    staff,
                    student(SECOND_USER)
                ]
            );

            // Urutan dan ID ganda tidak membuat isi yang berbeda; peserta lain dan aksi lain ya.
            let hash = |fake: &Fake| fake.bulks.lock().unwrap()[0].1.request_hash;
            let same = Fake::default();
            let ids = [PARTICIPANT, SECOND, unknown].map(|id| id.to_string());
            same.bulk(action, &ids).await.expect("diproses");
            assert_eq!(hash(&same), hash(&fake));
            let fewer = Fake::default();
            fewer.bulk(action, &ids[..2]).await.expect("diproses");
            assert_ne!(hash(&fewer), hash(&fake));
            let other = Fake::default();
            let opposite = match action {
                BulkAction::Unblock => BulkAction::ForceSubmit,
                BulkAction::ForceSubmit => BulkAction::Unblock,
            };
            other.bulk(opposite, &ids).await.expect("diproses");
            assert_ne!(hash(&other), hash(&fake));
        }
    }

    #[tokio::test]
    async fn tindakan_massal_hanya_melewati_peserta_di_luar_cakupan() {
        let ids = [PARTICIPANT, SECOND].map(|id| id.to_string());
        let fake = Fake {
            out_of_scope: Some(PARTICIPANT),
            ..Fake::default()
        };
        let done = fake
            .bulk(BulkAction::Unblock, &ids)
            .await
            .expect("sebagian");
        assert_eq!(
            done,
            BulkDone {
                processed: vec![SECOND],
                skipped: vec![(PARTICIPANT, BulkSkip::Forbidden)],
            }
        );
        assert_eq!(
            fake.bulks.lock().unwrap()[0].0.participants,
            [SECOND],
            "yang ditolak tidak sampai ke penyimpanan sebagai sasaran"
        );

        // Penolakan yang bukan soal cakupan berlaku untuk seluruh permintaan.
        let fake = Fake {
            suspended: true,
            ..Fake::default()
        };
        let err = fake.bulk(BulkAction::Unblock, &ids).await.expect_err("403");
        assert_eq!(err.code(), ErrorCode::TenantSuspended);
        fake.untouched();
    }

    #[tokio::test]
    async fn kiriman_ulang_tindakan_massal_tidak_mengirim_event_lagi() {
        let ids = [PARTICIPANT.to_string()];
        let first = BulkDone {
            processed: vec![PARTICIPANT],
            skipped: Vec::new(),
        };
        let fake = Fake {
            bulk_outcome: Some(BulkOutcome::Replayed(first.clone())),
            ..Fake::default()
        };
        let again = fake.bulk(BulkAction::ForceSubmit, &ids).await;
        assert_eq!(again.expect("hasil pertama"), first);
        assert!(fake.published.lock().unwrap().is_empty());

        let fake = Fake {
            bulk_outcome: Some(BulkOutcome::KeyConflict),
            ..Fake::default()
        };
        let err = fake.bulk(BulkAction::ForceSubmit, &ids).await;
        assert_eq!(err.expect_err("409").code(), ErrorCode::IdempotencyConflict);
        assert!(fake.published.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn pilihan_tindakan_massal_satu_sampai_dua_ratus() {
        let many = |count: u128| -> Vec<String> {
            (0..count)
                .map(|n| Uuid::from_u128(1000 + n).to_string())
                .collect()
        };
        let fake = Fake::default();
        let most = fake.bulk(BulkAction::Unblock, &many(200)).await;
        assert_eq!(most.expect("200").skipped.len(), 200);
        for (ids, code) in [
            (Vec::new(), "required"),
            (many(201), "invalid"),
            (
                vec![PARTICIPANT.to_string(), "bukan-uuid".to_owned()],
                "invalid",
            ),
        ] {
            let fake = Fake::default();
            let err = fake.bulk(BulkAction::Unblock, &ids).await.expect_err("422");
            let AppError::Validation { fields, .. } = err else {
                panic!("harus galat validasi: {err}");
            };
            assert_eq!(
                (fields[0].field.as_str(), fields[0].code.as_str()),
                ("participant_ids", code)
            );
            fake.untouched();
        }
    }
}
