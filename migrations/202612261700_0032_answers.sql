-- F1-12.1: jawaban siswa berversi (PRD STU-05, 8; BE §10.4, §13.3; Q-145 opsi a).
--
-- Satu baris per peserta dan soal. `created_at` disalin dari `exam_participants.started_at`, yang
-- diisi sekali dan tidak pernah berubah, sehingga jawaban satu peserta berada di satu partisi dan
-- kunci utama tetap menjamin satu baris per soal. Partisi dibuat job partition_maintenance.
CREATE TABLE answers (
    tenant_id       uuid         NOT NULL REFERENCES tenants (id),
    participant_id  uuid         NOT NULL,
    question_id     uuid         NOT NULL,
    created_at      timestamptz  NOT NULL,
    -- Persis seperti dikirim siswa, dengan ID dan indeks dari paper; JSON null = dikosongkan.
    value           jsonb        NOT NULL,
    -- Tanda ragu-ragu; memakai versi yang sama dengan jawabannya.
    doubtful        boolean      NOT NULL DEFAULT false,
    -- Penghitung klien; hanya versi lebih baru yang menggantikan (BE §13.3).
    version         bigint       NOT NULL CONSTRAINT answers_version_check CHECK (version > 0),
    updated_at      timestamptz  NOT NULL DEFAULT now(),
    PRIMARY KEY (tenant_id, participant_id, question_id, created_at),
    -- Hanya soal di paper peserta itu yang dapat dijawab.
    CONSTRAINT answers_question_order_fkey FOREIGN KEY (tenant_id, participant_id, question_id)
        REFERENCES participant_question_orders (tenant_id, participant_id, question_id)
) PARTITION BY RANGE (created_at);

ALTER TABLE answers ENABLE ROW LEVEL SECURITY;
ALTER TABLE answers FORCE ROW LEVEL SECURITY;

CREATE POLICY tenant_isolation ON answers
    TO ezcbt_app
    USING      (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid)
    WITH CHECK (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid);

-- Partisi bulan berjalan dan 3 bulan ke depan, agar sisipan pertama tidak menunggu job.
SELECT ensure_monthly_partitions(3);

GRANT SELECT, INSERT, UPDATE ON answers TO ezcbt_app;
