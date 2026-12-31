-- F2-07.1: lonceng notifikasi staf (PRD NTF-02, NTF-04, NTF-05, NTF-06, 8; Q-173 opsi a, ADR-0032).

-- Satu baris per kejadian; siapa yang boleh melihatnya diputuskan saat dibaca. Tidak dipartisi
-- (BE §10.4). `id` UUIDv7 adalah urutan lonceng. Nama dan judul dibaca dari tabel asalnya.
CREATE TABLE notifications (
    tenant_id       uuid         NOT NULL REFERENCES tenants (id),
    id              uuid         NOT NULL,
    created_at      timestamptz  NOT NULL DEFAULT now(),
    -- Nama event-nya (PRD 7.3); bentuk `data` menurut jenisnya ada di ADR-0032.
    kind            text         NOT NULL
                                 CONSTRAINT notifications_kind_check
                                 CHECK (kind IN ('violation', 'device_event', 'system_notice')),
    exam_id         uuid,
    student_id      uuid,
    participant_id  uuid,
    data            jsonb        NOT NULL
                                 CONSTRAINT notifications_data_check
                                 CHECK (jsonb_typeof(data) = 'object'),
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT notifications_exam_fkey FOREIGN KEY (tenant_id, exam_id)
        REFERENCES exams (tenant_id, id),
    CONSTRAINT notifications_student_fkey FOREIGN KEY (tenant_id, student_id)
        REFERENCES students (tenant_id, id),
    CONSTRAINT notifications_participant_fkey FOREIGN KEY (tenant_id, participant_id)
        REFERENCES exam_participants (tenant_id, id)
);

-- Penghapusan yang lebih tua dari masa simpan.
CREATE INDEX notifications_created_idx ON notifications (tenant_id, created_at);

-- Sudah dibaca sampai notifikasi mana. Tanpa foreign key ke `notifications`: barisnya dihapus
-- setelah masa simpan, penandanya tetap.
CREATE TABLE notification_reads (
    tenant_id     uuid  NOT NULL REFERENCES tenants (id),
    user_id       uuid  NOT NULL,
    read_through  uuid  NOT NULL,
    PRIMARY KEY (tenant_id, user_id),
    CONSTRAINT notification_reads_user_fkey FOREIGN KEY (tenant_id, user_id)
        REFERENCES users (tenant_id, id)
);

ALTER TABLE notifications ENABLE ROW LEVEL SECURITY;
ALTER TABLE notifications FORCE ROW LEVEL SECURITY;
ALTER TABLE notification_reads ENABLE ROW LEVEL SECURITY;
ALTER TABLE notification_reads FORCE ROW LEVEL SECURITY;

CREATE POLICY tenant_isolation ON notifications
    TO ezcbt_app
    USING      (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid)
    WITH CHECK (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid);

CREATE POLICY tenant_isolation ON notification_reads
    TO ezcbt_app
    USING      (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid)
    WITH CHECK (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid);

-- Isi notifikasi tidak bisa diubah; DELETE untuk job retensi.
GRANT SELECT, INSERT, DELETE ON notifications TO ezcbt_app;
GRANT SELECT, INSERT ON notification_reads TO ezcbt_app;
GRANT UPDATE (read_through) ON notification_reads TO ezcbt_app;

-- 19.00 UTC = 02.00 WIB, sejam sesudah `partition_maintenance`.
INSERT INTO job_schedules (kind, tenant_id, cron, next_run_at, enabled)
VALUES ('retention_purge', NULL, '0 19 * * *', now(), true);
