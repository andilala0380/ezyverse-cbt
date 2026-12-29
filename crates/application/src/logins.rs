//! Job `presence_status_sweep` (PRD PRC-01, 7.4; BE §11.7, §12; ADR-0024): status turunan *Sudah
//! Masuk* dikirim ke staf ujian hanya saat berubah.

use std::collections::HashMap;

use domain::exam::ExamId;
use domain::participant::{MonitorStatus, ParticipantId, ParticipantStatus};
use domain::student::StudentId;
use domain::tenant::TenantId;
use shared::error::AppError;

use crate::ports::identity::PortError;
use crate::ports::logins::{ActiveExam, LoginRosters, LoginTracker};
use crate::ports::realtime::{Event, EventPublisher};

#[derive(Clone)]
pub struct SweepLogins<R, T, P> {
    rosters: R,
    tracker: T,
    events: P,
}

impl<R: LoginRosters, T: LoginTracker, P: EventPublisher> SweepLogins<R, T, P> {
    pub fn new(rosters: R, tracker: T, events: P) -> Self {
        Self {
            rosters,
            tracker,
            events,
        }
    }

    /// Menjalankan putaran `round`, bernomor sama di semua worker, untuk tenant yang belum diambil
    /// worker lain. Mengembalikan jumlah perubahan yang dikirim. Galat satu tenant tidak
    /// menghentikan tenant lain; galat pertama dikembalikan setelah semua tenant diperiksa.
    pub async fn execute(&self, round: i64) -> Result<usize, AppError> {
        let mut sent = 0;
        let mut first_error = None;
        for tenant in self.rosters.tenants().await? {
            // Dragonfly tidak tersedia: sisa putaran dilewati, bukan menganggap siswa keluar.
            if !self.tracker.claim_round(tenant, round).await? {
                continue;
            }
            match self.sweep(tenant).await {
                Ok(count) => sent += count,
                Err(error) => {
                    first_error.get_or_insert(error);
                }
            }
        }
        match first_error {
            Some(error) => Err(error.into()),
            None => Ok(sent),
        }
    }

    async fn sweep(&self, tenant: TenantId) -> Result<usize, PortError> {
        let mut sent = 0;
        for ActiveExam { exam, waiting } in self.rosters.active(tenant).await? {
            let changes = self.tracker.changes(tenant, exam, &waiting).await?;
            if changes.is_empty() {
                continue;
            }
            let participants: HashMap<StudentId, Option<ParticipantId>> =
                waiting.iter().map(|w| (w.student, w.participant)).collect();
            for &(student, online) in &changes {
                let participant = participants.get(&student).copied().flatten();
                let status = MonitorStatus::of(ParticipantStatus::Terjadwal, online);
                self.notify(tenant, exam, participant, student, status)
                    .await;
            }
            sent += changes.len();
            // Siswa yang mulai di antara pembacaan dan pengiriman: event *Mulai*-nya bisa mendahului
            // event di atas, jadi status sebenarnya dikirim lagi. Yang mulai sesudah pembacaan ini
            // mengirim event-nya sendiri paling akhir.
            let students: Vec<StudentId> = changes.iter().map(|(student, _)| *student).collect();
            for late in self.rosters.started(tenant, exam, &students).await? {
                let status = MonitorStatus::of(late.status, false);
                self.notify(tenant, exam, Some(late.participant), late.student, status)
                    .await;
            }
        }
        Ok(sent)
    }

    async fn notify(
        &self,
        tenant: TenantId,
        exam: ExamId,
        participant: Option<ParticipantId>,
        student: StudentId,
        status: MonitorStatus,
    ) {
        let event = Event::ParticipantStatus {
            exam,
            participant,
            student,
            status,
        };
        self.events.publish(tenant, &event).await;
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use domain::identity::UserId;
    use uuid::Uuid;

    use super::*;
    use crate::ports::logins::{StartedStudent, WaitingStudent};

    const A: TenantId = TenantId::from_uuid(Uuid::from_u128(0xa));
    const B: TenantId = TenantId::from_uuid(Uuid::from_u128(0xb));
    const EXAM: ExamId = ExamId::from_uuid(Uuid::from_u128(0xe));
    const PARTICIPANT: ParticipantId = ParticipantId::from_uuid(Uuid::from_u128(0x9));

    fn student(n: u128) -> StudentId {
        StudentId::from_uuid(Uuid::from_u128(n))
    }

    fn waiting(n: u128, participant: Option<ParticipantId>) -> WaitingStudent {
        WaitingStudent {
            student: student(n),
            user: UserId::from_uuid(Uuid::from_u128(0x100 + n)),
            participant,
        }
    }

    fn event(
        n: u128,
        participant: Option<ParticipantId>,
        status: MonitorStatus,
    ) -> (TenantId, Event) {
        let event = Event::ParticipantStatus {
            exam: EXAM,
            participant,
            student: student(n),
            status,
        };
        (A, event)
    }

    /// Tenant A punya satu ujian aktif; tenant B gagal dibaca bila `broken`.
    #[derive(Default)]
    struct Fake {
        changes: Vec<(StudentId, bool)>,
        started: Vec<StartedStudent>,
        taken: bool,
        dragonfly_down: bool,
        broken: bool,
        rounds: Mutex<Vec<(TenantId, i64)>>,
        read: Mutex<Vec<TenantId>>,
        published: Mutex<Vec<(TenantId, Event)>>,
    }

    fn down() -> PortError {
        PortError::new(std::io::Error::other("tidak tersedia"))
    }

    impl LoginRosters for &Fake {
        async fn tenants(&self) -> Result<Vec<TenantId>, PortError> {
            // B lebih dulu agar kegagalannya terbukti tidak menghentikan A.
            Ok(vec![B, A])
        }

        async fn active(&self, tenant: TenantId) -> Result<Vec<ActiveExam>, PortError> {
            self.read.lock().unwrap().push(tenant);
            if tenant == B {
                return if self.broken {
                    Err(down())
                } else {
                    Ok(Vec::new())
                };
            }
            Ok(vec![ActiveExam {
                exam: EXAM,
                waiting: vec![waiting(1, None), waiting(2, Some(PARTICIPANT))],
            }])
        }

        async fn started(
            &self,
            _: TenantId,
            _: ExamId,
            students: &[StudentId],
        ) -> Result<Vec<StartedStudent>, PortError> {
            Ok(self
                .started
                .iter()
                .filter(|s| students.contains(&s.student))
                .copied()
                .collect())
        }
    }

    impl LoginTracker for &Fake {
        async fn claim_round(&self, tenant: TenantId, round: i64) -> Result<bool, PortError> {
            if self.dragonfly_down {
                return Err(down());
            }
            self.rounds.lock().unwrap().push((tenant, round));
            Ok(!self.taken)
        }

        async fn changes(
            &self,
            _: TenantId,
            _: ExamId,
            _: &[WaitingStudent],
        ) -> Result<Vec<(StudentId, bool)>, PortError> {
            Ok(self.changes.clone())
        }
    }

    impl EventPublisher for &Fake {
        async fn publish(&self, tenant: TenantId, event: &Event) {
            self.published.lock().unwrap().push((tenant, event.clone()));
        }
    }

    async fn run(fake: &Fake) -> Result<usize, AppError> {
        SweepLogins::new(fake, fake, fake).execute(7).await
    }

    #[tokio::test]
    async fn hanya_perubahan_dikirim_dengan_participant_id_bila_ada() {
        let fake = Fake {
            changes: vec![(student(1), true), (student(2), false)],
            ..Fake::default()
        };
        assert_eq!(run(&fake).await.unwrap(), 2);
        assert_eq!(*fake.rounds.lock().unwrap(), vec![(B, 7), (A, 7)]);
        assert_eq!(
            *fake.published.lock().unwrap(),
            vec![
                event(1, None, MonitorStatus::SudahLogin),
                event(2, Some(PARTICIPANT), MonitorStatus::Terjadwal),
            ]
        );
    }

    #[tokio::test]
    async fn tanpa_perubahan_tanpa_event() {
        let fake = Fake::default();
        assert_eq!(run(&fake).await.unwrap(), 0);
        assert!(fake.published.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn siswa_yang_sudah_mulai_dikirim_ulang_dengan_status_sebenarnya() {
        let fake = Fake {
            changes: vec![(student(1), true)],
            started: vec![StartedStudent {
                student: student(1),
                participant: PARTICIPANT,
                status: ParticipantStatus::Berlangsung,
            }],
            ..Fake::default()
        };
        run(&fake).await.unwrap();
        assert_eq!(
            *fake.published.lock().unwrap(),
            vec![
                event(1, None, MonitorStatus::SudahLogin),
                event(1, Some(PARTICIPANT), MonitorStatus::Berlangsung),
            ]
        );
    }

    #[tokio::test]
    async fn putaran_milik_worker_lain_dilewati_tanpa_membaca_database() {
        let fake = Fake {
            taken: true,
            changes: vec![(student(1), true)],
            ..Fake::default()
        };
        assert_eq!(run(&fake).await.unwrap(), 0);
        assert!(fake.read.lock().unwrap().is_empty());
        assert!(fake.published.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn dragonfly_mati_melewati_putaran_tanpa_event() {
        let fake = Fake {
            dragonfly_down: true,
            changes: vec![(student(1), false)],
            ..Fake::default()
        };
        assert!(run(&fake).await.is_err());
        assert!(fake.read.lock().unwrap().is_empty());
        assert!(fake.published.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn galat_satu_tenant_tidak_menghentikan_tenant_lain() {
        let fake = Fake {
            broken: true,
            changes: vec![(student(1), true)],
            ..Fake::default()
        };
        assert!(run(&fake).await.is_err());
        assert_eq!(fake.published.lock().unwrap().len(), 1);
    }
}
