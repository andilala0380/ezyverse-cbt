//! Pengirim progres jawaban node ini (BE §11.5, ADR-0026).

use std::future::Future;

use application::ports::monitoring::ProgressStore;
use application::ports::realtime::EventPublisher;
use application::progress::{PROGRESS_INTERVAL, PublishProgress};

/// Mengirim progres setiap [`PROGRESS_INTERVAL`] sampai `stop` selesai, lalu sekali lagi untuk
/// progres yang masih tertahan. Jeda dihitung sejak pengiriman sebelumnya selesai, sehingga dua
/// pengiriman tidak pernah lebih rapat dari itu.
pub async fn run<S, P>(progress: PublishProgress<S, P>, stop: impl Future<Output = ()>)
where
    S: ProgressStore,
    P: EventPublisher,
{
    tokio::pin!(stop);
    loop {
        tokio::select! {
            () = &mut stop => break,
            () = tokio::time::sleep(PROGRESS_INTERVAL) => progress.flush().await,
        }
    }
    progress.flush().await;
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use application::ports::monitoring::MonitoringPortError;
    use application::ports::realtime::{Event, ParticipantProgress};
    use application::progress::ProgressLog;
    use domain::exam::ExamId;
    use domain::participant::ParticipantId;
    use domain::student::StudentId;
    use domain::tenant::TenantId;
    use tokio::sync::oneshot;
    use tokio::time::{Instant, sleep};
    use uuid::Uuid;

    use super::*;

    const TENANT: TenantId = TenantId::from_uuid(Uuid::from_u128(1));

    fn participant(n: u128) -> ParticipantId {
        ParticipantId::from_uuid(Uuid::from_u128(n))
    }

    /// Query yang memakan waktu berbeda-beda, dan catatan kapan tiap peserta diterbitkan.
    #[derive(Clone, Default)]
    struct Fake {
        reads: Arc<Mutex<u64>>,
        published: Arc<Mutex<Vec<(Instant, ParticipantId)>>>,
    }

    impl ProgressStore for Fake {
        async fn progress(
            &self,
            _: TenantId,
            participants: &[ParticipantId],
        ) -> Result<Vec<(ExamId, ParticipantProgress)>, MonitoringPortError> {
            let slow = {
                let mut reads = self.reads.lock().unwrap();
                *reads += 1;
                if *reads % 2 == 1 { 700 } else { 0 }
            };
            sleep(Duration::from_millis(slow)).await;
            Ok(participants
                .iter()
                .map(|id| {
                    let progress = ParticipantProgress {
                        participant: *id,
                        student: StudentId::from_uuid(id.as_uuid()),
                        answered: 1,
                        doubtful: 0,
                    };
                    (ExamId::from_uuid(Uuid::nil()), progress)
                })
                .collect())
        }
    }

    impl EventPublisher for Fake {
        async fn publish(&self, _: TenantId, event: &Event) {
            let Event::ParticipantProgress { participants, .. } = event else {
                panic!("{event:?}");
            };
            let mut published = self.published.lock().unwrap();
            published.extend(participants.iter().map(|p| (Instant::now(), p.participant)));
        }
    }

    #[tokio::test(start_paused = true)]
    async fn paling_banyak_satu_progres_per_peserta_per_2_detik_dan_yang_terakhir_terkirim() {
        let fake = Fake::default();
        let log = ProgressLog::default();
        let (stop, stopped) = oneshot::channel::<()>();
        let task = tokio::spawn(run(
            PublishProgress::new(log.clone(), fake.clone(), fake.clone()),
            async {
                let _ = stopped.await;
            },
        ));
        // Dua siswa menjawab tiap 100 ms selama 20 detik.
        let started = Instant::now();
        for _ in 0..200 {
            log.changed(TENANT, participant(1));
            log.changed(TENANT, participant(2));
            sleep(Duration::from_millis(100)).await;
        }
        let sent = fake.published.lock().unwrap().clone();
        for n in [1, 2] {
            let times: Vec<_> = sent
                .iter()
                .filter(|(_, id)| *id == participant(n))
                .map(|(at, _)| *at)
                .collect();
            assert!((6..=10).contains(&times.len()), "{}", times.len());
            assert!(times[0] - started < Duration::from_secs(3));
            for pair in times.windows(2) {
                assert!(pair[1] - pair[0] >= PROGRESS_INTERVAL, "{pair:?}");
            }
        }

        // Jawaban terakhir sebelum node berhenti tetap terkirim.
        sleep(Duration::from_secs(10)).await;
        fake.published.lock().unwrap().clear();
        log.changed(TENANT, participant(3));
        stop.send(()).unwrap();
        task.await.unwrap();
        let last: Vec<_> = fake
            .published
            .lock()
            .unwrap()
            .iter()
            .map(|(_, id)| *id)
            .collect();
        assert_eq!(last, [participant(3)]);
    }
}
