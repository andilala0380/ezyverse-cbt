-- F2-11.1: izin pindah perangkat dan reset login (PRD AUTH-04..06, 8; BE §8.4; Q-157 opsi a,
-- ADR-0021).
--
-- Merujuk ujian dan siswa, bukan peserta: baris `exam_participants` baru ada setelah siswa mulai,
-- sedangkan reset login dapat diminta sebelumnya. Riwayatnya menjadi catatan perpindahan
-- perangkat di Laporan Pelanggaran (AUD-01), sehingga tidak pernah dihapus.
CREATE TABLE device_change_requests (
    tenant_id              uuid         NOT NULL REFERENCES tenants (id),
    id                     uuid         NOT NULL,
    exam_id                uuid         NOT NULL,
    student_id             uuid         NOT NULL,
    kind                   text         NOT NULL
                                        CONSTRAINT device_change_requests_kind_check
                                        CHECK (kind IN ('device_change', 'login_reset')),
    status                 text         NOT NULL DEFAULT 'pending'
                                        CONSTRAINT device_change_requests_status_check
                                        CHECK (status IN ('pending', 'approved', 'rejected')),
    -- Perangkat yang meminta izin (`sessions.device_id`, AUTH-08).
    device_id              text         NOT NULL,
    device_label           text,
    previous_device_label  text,
    ip                     inet,
    requested_at           timestamptz  NOT NULL DEFAULT now(),
    decided_by             uuid,
    decided_at             timestamptz,
    -- Alasan penolakan (Q-092); boleh kosong.
    reason                 text,
    -- Batas pemakaian izin: 15 menit sejak disetujui.
    expires_at             timestamptz,
    used_at                timestamptz,
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT device_change_requests_decision_check
        CHECK ((status = 'pending') = (decided_at IS NULL)
               AND (decided_at IS NULL) = (decided_by IS NULL)),
    CONSTRAINT device_change_requests_approval_check
        CHECK ((status = 'approved') = (expires_at IS NOT NULL)
               AND (used_at IS NULL OR status = 'approved')),
    CONSTRAINT device_change_requests_reason_check
        CHECK (reason IS NULL OR status = 'rejected'),
    CONSTRAINT device_change_requests_exam_fkey FOREIGN KEY (tenant_id, exam_id)
        REFERENCES exams (tenant_id, id),
    CONSTRAINT device_change_requests_student_fkey FOREIGN KEY (tenant_id, student_id)
        REFERENCES students (tenant_id, id),
    CONSTRAINT device_change_requests_decided_by_fkey FOREIGN KEY (tenant_id, decided_by)
        REFERENCES users (tenant_id, id)
);

-- Permintaan terakhir satu perangkat, dibaca setiap login.
CREATE INDEX device_change_requests_latest_idx
    ON device_change_requests (tenant_id, exam_id, student_id, device_id, requested_at DESC);

-- Paling banyak satu permintaan menunggu per ujian, siswa, dan perangkat.
CREATE UNIQUE INDEX device_change_requests_pending_key
    ON device_change_requests (tenant_id, exam_id, student_id, device_id)
    WHERE status = 'pending';

ALTER TABLE device_change_requests ENABLE ROW LEVEL SECURITY;
ALTER TABLE device_change_requests FORCE ROW LEVEL SECURITY;

CREATE POLICY tenant_isolation ON device_change_requests
    TO ezcbt_app
    USING      (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid)
    WITH CHECK (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid);

GRANT SELECT, INSERT, UPDATE ON device_change_requests TO ezcbt_app;

-- *Keluarkan sesi lama* (AUTH-07) melepas perangkat ujian siswa; keluar akun sendiri tidak.
ALTER TABLE sessions ADD COLUMN device_released_at timestamptz;

-- Kode galat baru di riwayat login (AUD-03, Q-054, Q-157).
ALTER TABLE login_logs DROP CONSTRAINT login_logs_outcome_check;
ALTER TABLE login_logs ADD CONSTRAINT login_logs_outcome_check
    CHECK (outcome IN ('success', 'invalid_credentials', 'account_blocked_violation',
                       'account_in_use', 'device_approval_pending', 'login_reset_pending',
                       'login_reset_unavailable', 'device_request_rejected'));
