//! Job `auto_submit_expired` (PRD PRC-10, NTF-04, 7.3; BE §12; Q-171 opsi a): peserta yang waktunya
//! habis tanpa mengumpulkan dikumpulkan sistem, seperti `AutoSubmitExpired` v1.6.

use domain::notification::Notice;
use domain::participant::{MonitorStatus, ParticipantStatus};
use domain::tenant::TenantId;
use shared::error::AppError;

use crate::ports::auto_submit::{ExpiredExam, ExpiredExams, ExpiredParticipant};
use crate::ports::identity::PortError;
use crate::ports::notifications::{NewNotification, NotificationLog};
use crate::ports::realtime::{Event, EventPublisher, StaffAudience};

#[derive(Clone)]
pub struct CollectExpired<S, P> {
    store: S,
    events: P,
}

impl<S: ExpiredExams + NotificationLog, P: EventPublisher> CollectExpired<S, P> {
    pub fn new(store: S, events: P) -> Self {
        Self { store, events }
    }

    /// Satu putaran untuk semua tenant; mengembalikan jumlah peserta yang dikumpulkan. Galat satu
    /// tenant tidak menghentikan tenant lain; galat pertama dikembalikan setelah semuanya diperiksa.
    pub async fn execute(&self) -> Result<u32, AppError> {
        let mut collected = 0;
        let mut first_error = None;
        for tenant in self.store.tenants().await? {
            match self.tenant(tenant).await {
                Ok(count) => collected += count,
                Err(error) => {
                    first_error.get_or_insert(error);
                }
            }
        }
        match first_error {
            Some(error) => Err(error.into()),
            None => Ok(collected),
        }
    }

    async fn tenant(&self, tenant: TenantId) -> Result<u32, PortError> {
        let mut collected = 0;
        for expired in self.store.expired(tenant).await? {
            let count = self.exam(tenant, &expired).await;
            if count > 0 {
                self.notify_staff(tenant, &expired, count).await;
            }
            collected += count;
        }
        Ok(collected)
    }

    /// Peserta yang gagal dicatat lalu dilewati; ia dicoba lagi pada putaran berikutnya.
    async fn exam(&self, tenant: TenantId, expired: &ExpiredExam) -> u32 {
        let mut count = 0;
        for one in &expired.participants {
            match self.store.collect(tenant, one.participant).await {
                Ok(true) => {
                    count += 1;
                    self.notify_participant(tenant, expired, one).await;
                }
                Ok(false) => {}
                Err(error) => tracing::error!(
                    %tenant,
                    exam = %expired.exam,
                    participant = %one.participant,
                    error = &error as &dyn std::error::Error,
                    "kumpul otomatis satu peserta gagal"
                ),
            }
        }
        count
    }

    async fn notify_participant(
        &self,
        tenant: TenantId,
        expired: &ExpiredExam,
        one: &ExpiredParticipant,
    ) {
        let status = Event::ParticipantStatus {
            exam: expired.exam,
            participant: Some(one.participant),
            student: one.student,
            status: MonitorStatus::of(ParticipantStatus::Selesai, false),
        };
        let submitted = Event::ForceSubmitted {
            user: one.user,
            exam: expired.exam,
            time_over: true,
        };
        for event in [status, submitted] {
            self.events.publish(tenant, &event).await;
        }
    }

    async fn notify_staff(&self, tenant: TenantId, expired: &ExpiredExam, count: u32) {
        let notification = NewNotification {
            exam: Some(expired.exam),
            student: None,
            participant: None,
            notice: Notice::AutoSubmitted { count },
        };
        self.store.record(tenant, &notification).await;
        for audience in [StaffAudience::ExamStaff, StaffAudience::Staff] {
            let event = Event::AutoSubmitted {
                audience,
                exam: expired.exam,
                exam_title: expired.title.clone(),
                count,
            };
            self.events.publish(tenant, &event).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use domain::exam::ExamId;
    use domain::identity::UserId;
    use domain::participant::ParticipantId;
    use domain::student::StudentId;
    use serde_json::{Value, json};
    use uuid::Uuid;

    use super::*;

    const A: TenantId = TenantId::from_uuid(Uuid::from_u128(0xa));
    const B: TenantId = TenantId::from_uuid(Uuid::from_u128(0xb));

    const fn id(n: u128) -> Uuid {
        Uuid::from_u128(n)
    }

    fn text(n: u128) -> String {
        id(n).to_string()
    }

    /// Peserta `n`: siswa `0x20 + n`, akun `0x30 + n`.
    fn one(n: u128) -> ExpiredParticipant {
        ExpiredParticipant {
            participant: ParticipantId::from_uuid(id(n)),
            student: StudentId::from_uuid(id(0x20 + n)),
            user: UserId::from_uuid(id(0x30 + n)),
        }
    }

    fn exam(n: u128, participants: &[u128]) -> ExpiredExam {
        ExpiredExam {
            exam: ExamId::from_uuid(id(n)),
            title: format!("Ujian {n:x}"),
            participants: participants.iter().map(|&n| one(n)).collect(),
        }
    }

    /// Tenant A punya `exams`; tenant B gagal dibaca bila `broken`.
    #[derive(Default)]
    struct Fake {
        exams: Vec<ExpiredExam>,
        /// Sudah tidak perlu dikumpulkan saat gilirannya.
        gone: Vec<u128>,
        failing: Vec<u128>,
        broken: bool,
        published: Mutex<Vec<(String, Value)>>,
    }

    fn down() -> PortError {
        PortError::new(std::io::Error::other("tidak tersedia"))
    }

    impl ExpiredExams for &Fake {
        async fn tenants(&self) -> Result<Vec<TenantId>, PortError> {
            // B lebih dulu agar kegagalannya terbukti tidak menghentikan A.
            Ok(vec![B, A])
        }

        async fn expired(&self, tenant: TenantId) -> Result<Vec<ExpiredExam>, PortError> {
            match (tenant == A, self.broken) {
                (true, _) => Ok(self.exams.clone()),
                (false, true) => Err(down()),
                (false, false) => Ok(Vec::new()),
            }
        }

        async fn preview(&self, tenant: TenantId) -> Result<Vec<ExpiredExam>, PortError> {
            self.expired(tenant).await
        }

        async fn collect(&self, _: TenantId, one: ParticipantId) -> Result<bool, PortError> {
            let n = one.as_uuid().as_u128();
            if self.failing.contains(&n) {
                return Err(down());
            }
            Ok(!self.gone.contains(&n))
        }
    }

    impl NotificationLog for &Fake {
        async fn record(&self, tenant: TenantId, new: &NewNotification) {
            assert_eq!(tenant, A);
            assert_eq!((new.student, new.participant), (None, None));
            let Notice::AutoSubmitted { count } = new.notice else {
                panic!("{new:?}");
            };
            let exam = new.exam.expect("ujian").to_string();
            let stored = ("notifikasi".to_owned(), json!([exam, count]));
            self.published.lock().unwrap().push(stored);
        }
    }

    impl EventPublisher for &Fake {
        async fn publish(&self, tenant: TenantId, event: &Event) {
            assert_eq!(tenant, A);
            let sent = (format!("{}@{}", event.kind(), event.topic()), event.data());
            self.published.lock().unwrap().push(sent);
        }
    }

    async fn run(fake: &Fake) -> Result<u32, AppError> {
        CollectExpired::new(fake, fake).execute().await
    }

    #[tokio::test]
    async fn siswa_dan_staf_diberi_tahu_per_peserta_lalu_satu_pemberitahuan_per_ujian() {
        let fake = Fake {
            exams: vec![exam(0xe1, &[1, 2])],
            ..Fake::default()
        };
        assert_eq!(run(&fake).await.unwrap(), 2);
        let exam = text(0xe1);
        let mut expected = Vec::new();
        for n in [1, 2] {
            expected.push((
                format!("participant_status@exam:{exam}:staff"),
                json!({
                    "participant_id": text(n), "exam_id": exam,
                    "student_id": text(0x20 + n), "status": "selesai",
                }),
            ));
            expected.push((
                format!("force_submitted@user:{}", text(0x30 + n)),
                json!({ "exam_id": exam, "reason": "time_over" }),
            ));
        }
        // Tersimpan lebih dulu, agar lonceng yang dimuat ulang karena event sudah berisi.
        expected.push(("notifikasi".to_owned(), json!([exam, 2])));
        for topic in [format!("exam:{exam}:staff"), "staff".to_owned()] {
            expected.push((
                format!("system_notice@{topic}"),
                json!({
                    "kind": "auto_submit", "exam_id": exam, "exam_title": "Ujian e1", "count": 2,
                }),
            ));
        }
        assert_eq!(*fake.published.lock().unwrap(), expected);
    }

    #[tokio::test]
    async fn hanya_yang_benar_dikumpulkan_dihitung_dan_yang_gagal_dilewati() {
        let fake = Fake {
            exams: vec![exam(0xe1, &[1, 2, 3]), exam(0xe2, &[4])],
            gone: vec![1, 4],
            failing: vec![2],
            ..Fake::default()
        };
        assert_eq!(run(&fake).await.unwrap(), 1);
        let published = fake.published.lock().unwrap();
        let notices: Vec<_> = published
            .iter()
            .filter(|(to, _)| to.starts_with("system_notice"))
            .map(|(_, data)| (data["exam_id"].clone(), data["count"].clone()))
            .collect();
        // Ujian e2 tanpa peserta yang dikumpulkan: tidak ada pemberitahuan.
        assert_eq!(notices, vec![(json!(text(0xe1)), json!(1)); 2]);
        assert_eq!(published.len(), 5, "{published:?}");
    }

    #[tokio::test]
    async fn tenant_yang_gagal_dibaca_tidak_menghentikan_tenant_lain() {
        let fake = Fake {
            exams: vec![exam(0xe1, &[1])],
            broken: true,
            ..Fake::default()
        };
        assert!(run(&fake).await.is_err());
        assert_eq!(fake.published.lock().unwrap().len(), 5);
    }
}
