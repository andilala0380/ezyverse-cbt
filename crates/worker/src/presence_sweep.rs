//! Job `presence_status_sweep` (BE §11.7, §12; ADR-0024): tiap 10 detik, tanpa tabel `jobs`. Putaran
//! dinomori dari jam dinding sehingga semua worker memakai nomor yang sama, dan tiap tenant
//! dikerjakan satu worker per putaran.

use std::future::Future;
use std::time::Duration;

use application::logins::SweepLogins;
use application::ports::logins::{LoginRosters, LoginTracker};
use application::ports::realtime::EventPublisher;
use domain::identity::PRESENCE_SWEEP_INTERVAL;
use time::OffsetDateTime;

use crate::runner::error_chain;

/// Putaran berikutnya setelah `now` dan jeda sampai saat itu.
fn next_round(now: OffsetDateTime) -> (i64, Duration) {
    let interval = i64::try_from(PRESENCE_SWEEP_INTERVAL.as_secs()).unwrap_or(i64::MAX);
    let round = now.unix_timestamp().div_euclid(interval) + 1;
    let starts = OffsetDateTime::from_unix_timestamp(round * interval).unwrap_or(now);
    (round, (starts - now).try_into().unwrap_or_default())
}

/// Berjalan sampai `shutdown` selesai; putaran yang sedang berjalan diselesaikan dulu. Putaran yang
/// terlewat karena putaran sebelumnya lama tidak dikejar.
pub async fn run<R, T, P>(sweep: SweepLogins<R, T, P>, shutdown: impl Future<Output = ()>)
where
    R: LoginRosters,
    T: LoginTracker,
    P: EventPublisher,
{
    tokio::pin!(shutdown);
    loop {
        let (round, wait) = next_round(OffsetDateTime::now_utc());
        tokio::select! {
            () = &mut shutdown => return,
            () = tokio::time::sleep(wait) => {}
        }
        match sweep.execute(round).await {
            Ok(sent) if sent > 0 => tracing::debug!(sent, "perubahan status Sudah Masuk dikirim"),
            Ok(_) => {}
            Err(error) => {
                tracing::warn!(error = %error_chain(&error), "pemeriksaan status Sudah Masuk gagal");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use time::macros::datetime;

    use super::*;

    #[test]
    fn putaran_mengikuti_kelipatan_10_detik_jam_dinding() {
        let (round, wait) = next_round(datetime!(2026-12-29 08:00:03.500 UTC));
        assert_eq!(wait, Duration::from_millis(6_500));
        // Worker lain dalam 10 detik yang sama mendapat nomor yang sama.
        let (same, _) = next_round(datetime!(2026-12-29 08:00:09.999 UTC));
        assert_eq!(same, round);
        // Tepat di awal putaran: putaran sesudahnya, bukan putaran yang sama dua kali.
        let (next, wait) = next_round(datetime!(2026-12-29 08:00:10 UTC));
        assert_eq!((next, wait), (round + 1, Duration::from_secs(10)));
    }
}
