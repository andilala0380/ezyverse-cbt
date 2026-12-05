//! Penjadwal berulang (BE §12, Q-049): job dari `job_schedules` dibuat dengan `dedupe_key`
//! `{kind}:{tenant_id}:{yyyyMMddHHmm}` (job platform: `{kind}:{yyyyMMddHHmm}`) dari waktu jatuh
//! temponya, sehingga beberapa worker tidak membuat duplikat. Jadwal yang terlewat (worker mati
//! berjam-jam) dijalankan sekali, lalu `next_run_at` maju ke kecocokan cron pertama setelah
//! waktu database saat itu.

use application::ports::jobs::{DueSchedule, ScheduledRun};
use time::OffsetDateTime;

use crate::cron::Cron;

/// [`application::ports::jobs::SchedulePlanner`] milik worker.
pub fn plan(schedule: &DueSchedule) -> Option<ScheduledRun> {
    let cron = match Cron::parse(&schedule.cron) {
        Ok(cron) => cron,
        Err(error) => {
            tracing::error!(kind = %schedule.kind, %error, "jadwal dilewati");
            return None;
        }
    };
    let Some(next_run_at) = cron.next_after(schedule.now) else {
        tracing::error!(kind = %schedule.kind, cron = %schedule.cron, "cron tidak pernah cocok; jadwal dilewati");
        return None;
    };
    let stamp = minute_stamp(schedule.due_at);
    let dedupe_key = match schedule.tenant_id {
        Some(tenant) => format!("{}:{}:{stamp}", schedule.kind, tenant.as_uuid()),
        None => format!("{}:{stamp}", schedule.kind),
    };
    Some(ScheduledRun {
        dedupe_key,
        next_run_at,
    })
}

/// `yyyyMMddHHmm` dalam UTC.
fn minute_stamp(at: OffsetDateTime) -> String {
    let at = at.to_offset(time::UtcOffset::UTC);
    format!(
        "{:04}{:02}{:02}{:02}{:02}",
        at.year(),
        u8::from(at.month()),
        at.day(),
        at.hour(),
        at.minute()
    )
}

#[cfg(test)]
mod tests {
    use domain::tenant::TenantId;
    use time::macros::datetime;
    use uuid::Uuid;

    use super::*;

    fn due(cron: &str, tenant: Option<TenantId>) -> DueSchedule {
        DueSchedule {
            kind: "partition_maintenance".into(),
            tenant_id: tenant,
            cron: cron.into(),
            due_at: datetime!(2026-12-03 18:00:30 UTC),
            now: datetime!(2026-12-05 10:00 UTC),
        }
    }

    #[test]
    fn jadwal_terlewat_dijalankan_sekali_lalu_maju_setelah_sekarang() {
        let run = plan(&due("0 18 * * *", None)).expect("rencana");
        assert_eq!(run.dedupe_key, "partition_maintenance:202612031800");
        assert_eq!(run.next_run_at, datetime!(2026-12-05 18:00 UTC));
    }

    #[test]
    fn kunci_job_tenant_memuat_tenant_id() {
        let tenant = TenantId::from_uuid(Uuid::from_u128(0x0193a000_0000_7000_8000_00000000a001));
        let run = plan(&due("*/5 * * * *", Some(tenant))).expect("rencana");
        assert_eq!(
            run.dedupe_key,
            "partition_maintenance:0193a000-0000-7000-8000-00000000a001:202612031800"
        );
    }

    #[test]
    fn cron_tidak_valid_atau_tidak_pernah_cocok_dilewati() {
        assert_eq!(plan(&due("bukan cron", None)), None);
        assert_eq!(plan(&due("0 0 30 2 *", None)), None);
    }
}
