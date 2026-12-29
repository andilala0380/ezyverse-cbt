-- F2-03.1: teguran pengawas (PRD PRC-03, PRC-12, STU-11, SET-06, 8; Q-165 opsi a, ADR-0028).

-- Preset pesan teguran sekolah (SET-06); bawaannya kelima preset v1.6. Diubah lewat F3-08.
ALTER TABLE tenant_settings
    ADD COLUMN warning_presets text[] NOT NULL
        DEFAULT ARRAY['Tolong jangan keluar dari tab ujian!',
                      'Fokus pada layar ujian Anda.',
                      'Dilarang berbicara atau bekerja sama dengan peserta lain.',
                      'Simpan ponsel Anda dan jangan gunakan selama ujian.',
                      'Waktu ujian hampir habis, periksa kembali jawaban Anda.']
        CONSTRAINT tenant_settings_warning_presets_check
        CHECK (array_position(warning_presets, NULL) IS NULL);

-- Satu teguran untuk satu peserta. Tidak dipartisi (BE §10.4). `created_at` waktu server saat
-- terkirim; `acknowledged_at` waktu server saat siswa pertama kali menekan *Saya Mengerti*.
CREATE TABLE exam_warnings (
    tenant_id        uuid         NOT NULL REFERENCES tenants (id),
    id               uuid         NOT NULL,
    created_at       timestamptz  NOT NULL DEFAULT now(),
    exam_id          uuid         NOT NULL,
    participant_id   uuid         NOT NULL,
    message          text         NOT NULL
                                  CONSTRAINT exam_warnings_message_check
                                  CHECK (char_length(message) BETWEEN 1 AND 300),
    -- Staf pelaku (PRC-12).
    created_by       uuid         NOT NULL,
    acknowledged_at  timestamptz,
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT exam_warnings_exam_fkey FOREIGN KEY (tenant_id, exam_id)
        REFERENCES exams (tenant_id, id),
    CONSTRAINT exam_warnings_participant_fkey FOREIGN KEY (tenant_id, participant_id)
        REFERENCES exam_participants (tenant_id, id),
    CONSTRAINT exam_warnings_created_by_fkey FOREIGN KEY (tenant_id, created_by)
        REFERENCES users (tenant_id, id)
);

-- Teguran seorang peserta, terlama lebih dulu.
CREATE INDEX exam_warnings_participant_idx
    ON exam_warnings (tenant_id, participant_id, created_at);

ALTER TABLE exam_warnings ENABLE ROW LEVEL SECURITY;
ALTER TABLE exam_warnings FORCE ROW LEVEL SECURITY;

CREATE POLICY tenant_isolation ON exam_warnings
    TO ezcbt_app
    USING      (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid)
    WITH CHECK (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid);

-- Teguran yang sudah terkirim tidak bisa diubah atau dihapus aplikasi, selain konfirmasinya.
GRANT SELECT, INSERT ON exam_warnings TO ezcbt_app;
GRANT UPDATE (acknowledged_at) ON exam_warnings TO ezcbt_app;
