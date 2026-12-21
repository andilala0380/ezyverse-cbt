-- F1-10.1: peserta ujian dan jejak status (PRD EXM-11, 8; BE §13.5; Q-130 opsi a).
--
-- Baris peserta dibuat malas berstatus `terjadwal` saat pertama dibutuhkan (mulai di F1-11.1);
-- siswa peserta tanpa baris dianggap `terjadwal`. *Sudah Masuk/Login* tidak disimpan, diturunkan
-- dari presence (BE §7.4). Perpindahan status hanya lewat adapter yang memeriksa diagram EXM-11
-- dan mencatat jejaknya dalam transaksi yang sama.

CREATE TABLE exam_participants (
    tenant_id        uuid         NOT NULL REFERENCES tenants (id),
    id               uuid         NOT NULL,
    exam_id          uuid         NOT NULL,
    student_id       uuid         NOT NULL,
    status           text         NOT NULL DEFAULT 'terjadwal'
                                  CONSTRAINT exam_participants_status_check
                                  CHECK (status IN ('terjadwal', 'berlangsung', 'diblokir', 'selesai')),
    -- Diisi `start` pertama dan tidak berubah oleh Keluarkan atau Buka Kembali.
    started_at       timestamptz,
    -- Diisi saat masuk `selesai`, dikosongkan Buka Kembali.
    finished_at      timestamptz,
    -- Diisi Buka blokir; strike dihitung sejak waktu ini (BE §13.6, F1-14.1).
    strike_reset_at  timestamptz,
    created_at       timestamptz  NOT NULL DEFAULT now(),
    updated_at       timestamptz  NOT NULL DEFAULT now(),
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT exam_participants_exam_student_key UNIQUE (tenant_id, exam_id, student_id),
    CONSTRAINT exam_participants_started_check
        CHECK (status = 'terjadwal' OR started_at IS NOT NULL),
    CONSTRAINT exam_participants_finished_check
        CHECK ((status = 'selesai') = (finished_at IS NOT NULL)),
    CONSTRAINT exam_participants_exam_fkey FOREIGN KEY (tenant_id, exam_id)
        REFERENCES exams (tenant_id, id),
    CONSTRAINT exam_participants_student_fkey FOREIGN KEY (tenant_id, student_id)
        REFERENCES students (tenant_id, id)
);

-- Ringkasan status per ujian (PRD 8, PRC-01).
CREATE INDEX exam_participants_exam_status_idx ON exam_participants (tenant_id, exam_id, status);
CREATE INDEX exam_participants_student_idx ON exam_participants (tenant_id, student_id);

-- Jejak perpindahan status, hanya ditambah. Pembuatan baris `terjadwal` tidak dicatat.
CREATE TABLE participant_status_history (
    tenant_id       uuid         NOT NULL REFERENCES tenants (id),
    id              uuid         NOT NULL,
    participant_id  uuid         NOT NULL,
    from_status     text         NOT NULL
                                 CONSTRAINT participant_status_history_from_check
                                 CHECK (from_status IN ('terjadwal', 'berlangsung', 'diblokir', 'selesai')),
    to_status       text         NOT NULL
                                 CONSTRAINT participant_status_history_to_check
                                 CHECK (to_status IN ('terjadwal', 'berlangsung', 'diblokir', 'selesai')),
    event           text         NOT NULL
                                 CONSTRAINT participant_status_history_event_check
                                 CHECK (event IN ('start', 'block', 'unblock', 'submit', 'force_submit',
                                                  'auto_submit', 'reopen', 'kick')),
    actor_type      text         NOT NULL
                                 CONSTRAINT participant_status_history_actor_type_check
                                 CHECK (actor_type IN ('user', 'system')),
    -- Wajib untuk pelaku `user`, kosong untuk `system`.
    actor_id        uuid,
    created_at      timestamptz  NOT NULL DEFAULT now(),
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT participant_status_history_actor_check
        CHECK ((actor_type = 'user') = (actor_id IS NOT NULL)),
    CONSTRAINT participant_status_history_participant_fkey FOREIGN KEY (tenant_id, participant_id)
        REFERENCES exam_participants (tenant_id, id),
    CONSTRAINT participant_status_history_actor_fkey FOREIGN KEY (tenant_id, actor_id)
        REFERENCES users (tenant_id, id)
);

CREATE INDEX participant_status_history_participant_idx
    ON participant_status_history (tenant_id, participant_id, created_at);

ALTER TABLE exam_participants ENABLE ROW LEVEL SECURITY;
ALTER TABLE exam_participants FORCE ROW LEVEL SECURITY;

CREATE POLICY tenant_isolation ON exam_participants
    TO ezcbt_app
    USING      (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid)
    WITH CHECK (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid);

ALTER TABLE participant_status_history ENABLE ROW LEVEL SECURITY;
ALTER TABLE participant_status_history FORCE ROW LEVEL SECURITY;

CREATE POLICY tenant_isolation ON participant_status_history
    TO ezcbt_app
    USING      (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid)
    WITH CHECK (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid);

GRANT SELECT, INSERT, UPDATE ON exam_participants TO ezcbt_app;
GRANT SELECT, INSERT ON participant_status_history TO ezcbt_app;
