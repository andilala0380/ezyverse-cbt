-- F1-14.1: anti-cheat server (PRD AC-02, AC-03, AC-04, AC-06, 8, 9; BE §10.4, §13.6; Q-134 opsi a).
--
-- Dua tabel log berpartisi per bulan (BE §10.4); partisi dibuat job partition_maintenance.
-- Keduanya append-only bagi aplikasi: riwayat pelanggaran tidak pernah dihapus (AC-04), dan
-- penghapusan data lama hanya lewat retensi partisi (PRD 10.3).
--
-- Idempotensi lewat `client_event_id` tidak memakai UNIQUE, karena UNIQUE di tabel berpartisi
-- wajib memuat `created_at`. Adapter mengunci baris peserta `FOR UPDATE` lalu mencari
-- `(participant_id, client_event_id)` sebelum menyisipkan (Q-134 opsi a).

-- Pelanggaran (AC-02, AC-03). Strike = baris dengan `created_at` (waktu server) sejak
-- `exam_participants.strike_reset_at`. `occurred_at` waktu perangkat, hanya informasi.
CREATE TABLE exam_violations (
    tenant_id        uuid         NOT NULL REFERENCES tenants (id),
    id               uuid         NOT NULL,
    created_at       timestamptz  NOT NULL DEFAULT now(),
    exam_id          uuid         NOT NULL,
    participant_id   uuid         NOT NULL,
    client_event_id  uuid         NOT NULL,
    type             text         NOT NULL
                                  CONSTRAINT exam_violations_type_check
                                  CHECK (type IN ('fullscreen_exit', 'tab_hidden', 'window_blur')),
    occurred_at      timestamptz  NOT NULL,
    -- Diisi pengawas saat menandai pelanggaran selesai ditinjau (tugas berikutnya).
    resolved_at      timestamptz,
    resolved_by      uuid,
    -- Diisi saat peserta yang diblokir pelanggaran ini dibuka blokirnya (PRC-05).
    unblocked_at     timestamptz,
    unblocked_by     uuid,
    PRIMARY KEY (tenant_id, created_at, id),
    CONSTRAINT exam_violations_resolved_check
        CHECK ((resolved_at IS NULL) = (resolved_by IS NULL)),
    CONSTRAINT exam_violations_unblocked_check
        CHECK ((unblocked_at IS NULL) = (unblocked_by IS NULL)),
    CONSTRAINT exam_violations_exam_fkey FOREIGN KEY (tenant_id, exam_id)
        REFERENCES exams (tenant_id, id),
    CONSTRAINT exam_violations_participant_fkey FOREIGN KEY (tenant_id, participant_id)
        REFERENCES exam_participants (tenant_id, id),
    CONSTRAINT exam_violations_resolved_by_fkey FOREIGN KEY (tenant_id, resolved_by)
        REFERENCES users (tenant_id, id),
    CONSTRAINT exam_violations_unblocked_by_fkey FOREIGN KEY (tenant_id, unblocked_by)
        REFERENCES users (tenant_id, id)
) PARTITION BY RANGE (created_at);

-- Pencarian idempotensi dan hitung strike per peserta.
CREATE INDEX exam_violations_participant_idx
    ON exam_violations (tenant_id, participant_id, client_event_id);

-- Indikasi fokus (AC-06): bukan strike, paling banyak 100 per peserta (dibatasi adapter).
CREATE TABLE exam_focus_indicators (
    tenant_id        uuid         NOT NULL REFERENCES tenants (id),
    id               uuid         NOT NULL,
    created_at       timestamptz  NOT NULL DEFAULT now(),
    exam_id          uuid         NOT NULL,
    participant_id   uuid         NOT NULL,
    client_event_id  uuid         NOT NULL,
    type             text         NOT NULL
                                  CONSTRAINT exam_focus_indicators_type_check
                                  CHECK (type IN ('focus_api_spoofed', 'focus_lost_without_blur',
                                                  'render_stalled')),
    occurred_at      timestamptz  NOT NULL,
    PRIMARY KEY (tenant_id, created_at, id),
    CONSTRAINT exam_focus_indicators_exam_fkey FOREIGN KEY (tenant_id, exam_id)
        REFERENCES exams (tenant_id, id),
    CONSTRAINT exam_focus_indicators_participant_fkey FOREIGN KEY (tenant_id, participant_id)
        REFERENCES exam_participants (tenant_id, id)
) PARTITION BY RANGE (created_at);

CREATE INDEX exam_focus_indicators_participant_idx
    ON exam_focus_indicators (tenant_id, participant_id, client_event_id);

ALTER TABLE exam_violations ENABLE ROW LEVEL SECURITY;
ALTER TABLE exam_violations FORCE ROW LEVEL SECURITY;

CREATE POLICY tenant_isolation ON exam_violations
    TO ezcbt_app
    USING      (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid)
    WITH CHECK (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid);

ALTER TABLE exam_focus_indicators ENABLE ROW LEVEL SECURITY;
ALTER TABLE exam_focus_indicators FORCE ROW LEVEL SECURITY;

CREATE POLICY tenant_isolation ON exam_focus_indicators
    TO ezcbt_app
    USING      (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid)
    WITH CHECK (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid);

-- Partisi bulan berjalan dan 3 bulan ke depan, agar sisipan pertama tidak menunggu job.
SELECT ensure_monthly_partitions(3);

GRANT SELECT, INSERT ON exam_violations, exam_focus_indicators TO ezcbt_app;
