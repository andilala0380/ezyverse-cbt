//! Tindakan pengawas pada seorang peserta (PRD PRC-03, PRC-12; Q-165 opsi a, ADR-0028).
//!
//! - **Izin** diperiksa pada `Participant` lengkap dengan sesi, ruang, dan kelasnya, sehingga
//!   penugasan bercakupan berlaku. Peserta dari ujian lain dijawab `not_found` (`participant`).
//! - **Peringatkan:** pesan 1–300 karakter setelah dipangkas; hanya untuk peserta yang layar
//!   ujiannya masih terbuka, selain itu `invalid_transition` dengan `details.status`. Event dikirim
//!   sesudah commit; siswa yang sedang terputus menerimanya lewat `state`.

use domain::authz::catalog::perm;
use domain::exam::ExamId;
use domain::participant::ParticipantId;
use domain::warning::WARNING_MAX_CHARS;
use shared::error::AppError;

use crate::exams;
use crate::master::Fields;
use crate::ports::authz::{Action, Authorizer, ParticipantRef, Principal, Resource, Target};
use crate::ports::exams::ExamStore;
use crate::ports::proctoring::{
    NewWarning, ProctorPortError, ProctorStore, ProctoredParticipant, SentWarning, WarnOutcome,
};
use crate::ports::realtime::{Event, EventPublisher};
use crate::student_exams::not_running;

/// Nama entitas di `details.entity`.
const ENTITY: &str = "participant";

impl From<ProctorPortError> for AppError {
    fn from(err: ProctorPortError) -> Self {
        AppError::internal(err)
    }
}

#[derive(Clone)]
pub struct ProctorParticipants<E, S, P, A> {
    exams: E,
    store: S,
    publisher: P,
    authorizer: A,
}

impl<E, S, P, A> ProctorParticipants<E, S, P, A>
where
    E: ExamStore,
    S: ProctorStore,
    P: EventPublisher,
    A: Authorizer,
{
    pub fn new(exams: E, store: S, publisher: P, authorizer: A) -> Self {
        Self {
            exams,
            store,
            publisher,
            authorizer,
        }
    }

    /// Peserta `participant` di `exam` bila pelaku boleh `action` atasnya.
    async fn permit(
        &self,
        who: &Principal,
        exam: ExamId,
        participant: ParticipantId,
        action: Action,
    ) -> Result<ProctoredParticipant, AppError> {
        let found = self
            .exams
            .find(who.tenant, exam)
            .await?
            .ok_or_else(|| AppError::not_found(exams::ENTITY))?;
        let proctored = self
            .store
            .participant(who.tenant, exam, participant)
            .await?
            .ok_or_else(|| AppError::not_found(ENTITY))?;
        let resource = Resource {
            tenant: who.tenant,
            target: Target::Participant(ParticipantRef {
                id: participant.as_uuid(),
                exam: exams::exam_ref(&found),
                session_slot_id: proctored.session_slot,
                room_id: proctored.room,
                class_id: Some(proctored.class),
            }),
        };
        self.authorizer.authorize(who, action, &resource).await?;
        Ok(proctored)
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
}

#[cfg(test)]
mod tests {
    use std::net::{IpAddr, Ipv4Addr};
    use std::sync::Mutex;

    use domain::exam::ExamToken;
    use domain::identity::{SessionId, UserId};
    use domain::master::{ExamTypeId, SubjectId};
    use domain::participant::ParticipantStatus;
    use domain::question_bank::QuestionPackageId;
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
    const STUDENT_USER: UserId = UserId::from_uuid(Uuid::from_u128(6));
    const SLOT: Uuid = Uuid::from_u128(7);
    const ROOM: Uuid = Uuid::from_u128(8);
    const CLASS: Uuid = Uuid::from_u128(9);
    const WARNING: WarningId = WarningId::from_uuid(Uuid::from_u128(10));
    const SENT: SentWarning = SentWarning {
        id: WARNING,
        sent_at: OffsetDateTime::UNIX_EPOCH,
    };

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
        outcome: Option<WarnOutcome>,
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
            ProctorParticipants::new(self, self, self, self)
                .warn(&who(), exam, participant, message)
                .await
        }

        /// Tidak ada yang tercatat atau terkirim.
        fn untouched(&self) {
            assert!(self.warned.lock().unwrap().is_empty());
            assert!(self.published.lock().unwrap().is_empty());
        }
    }

    impl ProctorStore for &Fake {
        async fn participant(
            &self,
            tenant: TenantId,
            exam: ExamId,
            participant: ParticipantId,
        ) -> Result<Option<ProctoredParticipant>, ProctorPortError> {
            assert_eq!((tenant, exam), (TENANT, EXAM));
            Ok(
                (participant == PARTICIPANT).then_some(ProctoredParticipant {
                    user: STUDENT_USER,
                    session_slot: Some(SLOT),
                    room: Some(ROOM),
                    class: CLASS,
                }),
            )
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
            if self.denied {
                return Err(AppError::Forbidden {
                    reason: DenyReason::Forbidden,
                    details: json!({}),
                });
            }
            Ok(())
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
}
