-- F2-06.1: Kumpulkan otomatis saat waktu habis (PRD PRC-10; BE §12; Q-171 opsi a).

-- Peserta yang masih mengerjakan dicari tiap menit di semua ujian tenant.
CREATE INDEX exam_participants_running_idx ON exam_participants (tenant_id)
    WHERE status IN ('berlangsung', 'diblokir');

-- Tiap menit, satu jadwal platform untuk semua tenant seperti `assignment_expiry`; setelan
-- `tenant_settings.auto_submit_expired` dibaca saat job berjalan.
INSERT INTO job_schedules (kind, tenant_id, cron, next_run_at, enabled)
VALUES ('auto_submit_expired', NULL, '* * * * *', now(), true);
