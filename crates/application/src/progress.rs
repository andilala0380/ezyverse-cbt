//! Progres jawaban untuk Live Monitoring (PRD 7.3, 7.4; BE §11.5; Q-162 opsi a, ADR-0026).
//!
//! Simpan jawaban hanya mencatat pesertanya di [`ProgressLog`]. [`PublishProgress::flush`], yang
//! dipanggil tiap [`PROGRESS_INTERVAL`], menghitung progres semuanya dengan satu query per tenant,
//! lalu menerbitkan satu event per ujian. Simpan jawaban tidak pernah menunggu keduanya.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use domain::exam::ExamId;
use domain::participant::ParticipantId;
use domain::tenant::TenantId;

use crate::ports::monitoring::ProgressStore;
use crate::ports::realtime::{Event, EventPublisher, ParticipantProgress};

/// Jeda antar pengiriman satu node: paling banyak satu progres per peserta (PRD 7.4).
pub const PROGRESS_INTERVAL: Duration = Duration::from_secs(2);

type Changed = HashMap<TenantId, HashSet<ParticipantId>>;

/// Peserta yang jawabannya berubah sejak pengiriman terakhir di node ini.
#[derive(Debug, Clone, Default)]
pub struct ProgressLog {
    changed: Arc<Mutex<Changed>>,
}

impl ProgressLog {
    fn lock(&self) -> MutexGuard<'_, Changed> {
        self.changed.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn changed(&self, tenant: TenantId, participant: ParticipantId) {
        self.lock().entry(tenant).or_default().insert(participant);
    }

    #[cfg(test)]
    pub(crate) fn pending(&self) -> Vec<(TenantId, ParticipantId)> {
        self.lock()
            .iter()
            .flat_map(|(tenant, ids)| ids.iter().map(|id| (*tenant, *id)))
            .collect()
    }

    fn take(&self) -> Changed {
        std::mem::take(&mut self.lock())
    }
}

/// Mengirim progres peserta yang tercatat di [`ProgressLog`].
#[derive(Clone)]
pub struct PublishProgress<S, P> {
    log: ProgressLog,
    store: S,
    events: P,
}

impl<S: ProgressStore, P: EventPublisher> PublishProgress<S, P> {
    pub fn new(log: ProgressLog, store: S, events: P) -> Self {
        Self { log, store, events }
    }

    /// Satu `participant_progress` per ujian yang pesertanya berubah. Tenant yang gagal dibaca
    /// dicoba lagi di putaran berikutnya tanpa menahan tenant lain.
    pub async fn flush(&self) {
        for (tenant, participants) in self.log.take() {
            let ids: Vec<_> = participants.into_iter().collect();
            let progress = match self.store.progress(tenant, &ids).await {
                Ok(progress) => progress,
                Err(error) => {
                    tracing::warn!(%tenant, %error, "progres peserta gagal dibaca; dicoba lagi");
                    for id in ids {
                        self.log.changed(tenant, id);
                    }
                    continue;
                }
            };
            let mut exams: BTreeMap<ExamId, Vec<ParticipantProgress>> = BTreeMap::new();
            for (exam, participant) in progress {
                exams.entry(exam).or_default().push(participant);
            }
            for (exam, participants) in exams {
                let event = Event::ParticipantProgress { exam, participants };
                self.events.publish(tenant, &event).await;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use domain::student::StudentId;
    use uuid::Uuid;

    use super::*;
    use crate::ports::monitoring::MonitoringPortError;

    const A: TenantId = TenantId::from_uuid(Uuid::from_u128(1));
    const B: TenantId = TenantId::from_uuid(Uuid::from_u128(2));

    fn participant(n: u128) -> ParticipantId {
        ParticipantId::from_uuid(Uuid::from_u128(n))
    }

    /// Peserta genap di ujian 0, ganjil di ujian 1.
    fn exam(n: u128) -> ExamId {
        ExamId::from_uuid(Uuid::from_u128(n % 2))
    }

    fn progress(n: u128) -> ParticipantProgress {
        ParticipantProgress {
            participant: participant(n),
            student: StudentId::from_uuid(Uuid::from_u128(100 + n)),
            answered: 3,
            doubtful: 1,
        }
    }

    #[derive(Default)]
    struct Fake {
        /// Tenant yang query-nya gagal.
        down: Mutex<Option<TenantId>>,
        reads: Mutex<u32>,
        published: Mutex<Vec<(TenantId, Event)>>,
    }

    impl ProgressStore for &Fake {
        async fn progress(
            &self,
            tenant: TenantId,
            participants: &[ParticipantId],
        ) -> Result<Vec<(ExamId, ParticipantProgress)>, MonitoringPortError> {
            *self.reads.lock().unwrap() += 1;
            if *self.down.lock().unwrap() == Some(tenant) {
                return Err(MonitoringPortError::new("database tidak tersedia"));
            }
            let mut ids: Vec<_> = participants
                .iter()
                .map(|id| id.as_uuid().as_u128())
                .collect();
            ids.sort_unstable();
            Ok(ids.into_iter().map(|n| (exam(n), progress(n))).collect())
        }
    }

    impl EventPublisher for &Fake {
        async fn publish(&self, tenant: TenantId, event: &Event) {
            self.published.lock().unwrap().push((tenant, event.clone()));
        }
    }

    fn event(exam_of: u128, participants: &[u128]) -> Event {
        Event::ParticipantProgress {
            exam: exam(exam_of),
            participants: participants.iter().map(|n| progress(*n)).collect(),
        }
    }

    #[tokio::test]
    async fn satu_event_per_ujian_dan_peserta_yang_sama_sekali() {
        let fake = Fake::default();
        let log = ProgressLog::default();
        let publish = PublishProgress::new(log.clone(), &fake, &fake);
        for n in [2, 3, 2, 4, 2] {
            log.changed(A, participant(n));
        }
        publish.flush().await;
        assert_eq!(
            *fake.reads.lock().unwrap(),
            1,
            "satu query untuk semua peserta"
        );
        assert_eq!(
            std::mem::take(&mut *fake.published.lock().unwrap()),
            [(A, event(0, &[2, 4])), (A, event(1, &[3]))]
        );

        // Tanpa perubahan baru, tidak ada query maupun event.
        publish.flush().await;
        assert_eq!(*fake.reads.lock().unwrap(), 1);
        assert_eq!(*fake.published.lock().unwrap(), []);
    }

    #[tokio::test]
    async fn tenant_yang_gagal_dibaca_dicoba_lagi_tanpa_menahan_yang_lain() {
        let fake = Fake::default();
        let log = ProgressLog::default();
        let publish = PublishProgress::new(log.clone(), &fake, &fake);
        *fake.down.lock().unwrap() = Some(A);
        log.changed(A, participant(2));
        log.changed(B, participant(4));
        publish.flush().await;
        assert_eq!(
            std::mem::take(&mut *fake.published.lock().unwrap()),
            [(B, event(0, &[4]))]
        );

        *fake.down.lock().unwrap() = None;
        publish.flush().await;
        assert_eq!(*fake.published.lock().unwrap(), [(A, event(0, &[2]))]);
    }
}
