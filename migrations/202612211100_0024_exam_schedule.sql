-- F1-08.2: jadwal per sesi, kelas peserta, filter agama, dan potong keterlambatan (PRD EXM-05..08,
-- 8; Q-129 opsi a).
--
-- Jadwal dan kelas peserta diganti seluruhnya setiap kali ujian disimpan. Sesi dan kelas yang
-- dirujuk harus belum dihapus saat ujian disimpan (dicek adapter dengan kunci FOR SHARE); sesi
-- dan kelas yang masih dirujuk ujian belum terhapus tidak dapat dihapus (FOR UPDATE).

-- NULL = semua agama; selain itu salah satu `tenant_settings.religions` dengan ejaannya saat ditulis
-- (diperiksa use case, termasuk ejaan lain EXM-08).
ALTER TABLE exams
    ADD COLUMN religion_filter text CONSTRAINT exams_religion_filter_check
                                    CHECK (religion_filter = btrim(religion_filter)
                                           AND religion_filter <> ''),
    -- Potong waktu keterlambatan sejak sesi dimulai (EXM-07; BE §13.2).
    ADD COLUMN late_cut boolean NOT NULL DEFAULT false;

-- Jendela waktu ujian per sesi (EXM-06). Jendela antarsesi boleh tumpang tindih.
CREATE TABLE exam_session_windows (
    tenant_id        uuid         NOT NULL REFERENCES tenants (id),
    exam_id          uuid         NOT NULL,
    session_slot_id  uuid         NOT NULL,
    starts_at        timestamptz  NOT NULL,
    ends_at          timestamptz  NOT NULL,
    PRIMARY KEY (tenant_id, exam_id, session_slot_id),
    CONSTRAINT exam_session_windows_range_check CHECK (ends_at > starts_at),
    CONSTRAINT exam_session_windows_exam_fkey FOREIGN KEY (tenant_id, exam_id)
        REFERENCES exams (tenant_id, id),
    CONSTRAINT exam_session_windows_slot_fkey FOREIGN KEY (tenant_id, session_slot_id)
        REFERENCES exam_session_slots (tenant_id, id)
);

-- Pemeriksaan "sesi masih dipakai ujian".
CREATE INDEX exam_session_windows_slot_idx ON exam_session_windows (tenant_id, session_slot_id);

-- Kelas peserta ujian (EXM-05).
CREATE TABLE exam_classes (
    tenant_id  uuid NOT NULL REFERENCES tenants (id),
    exam_id    uuid NOT NULL,
    class_id   uuid NOT NULL,
    PRIMARY KEY (tenant_id, exam_id, class_id),
    CONSTRAINT exam_classes_exam_fkey FOREIGN KEY (tenant_id, exam_id)
        REFERENCES exams (tenant_id, id),
    CONSTRAINT exam_classes_class_fkey FOREIGN KEY (tenant_id, class_id)
        REFERENCES classes (tenant_id, id)
);

-- Pemeriksaan "kelas masih dipakai ujian" dan aturan lihat cakupan `class`.
CREATE INDEX exam_classes_class_idx ON exam_classes (tenant_id, class_id);

ALTER TABLE exam_session_windows ENABLE ROW LEVEL SECURITY;
ALTER TABLE exam_session_windows FORCE ROW LEVEL SECURITY;

CREATE POLICY tenant_isolation ON exam_session_windows
    TO ezcbt_app
    USING      (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid)
    WITH CHECK (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid);

ALTER TABLE exam_classes ENABLE ROW LEVEL SECURITY;
ALTER TABLE exam_classes FORCE ROW LEVEL SECURITY;

CREATE POLICY tenant_isolation ON exam_classes
    TO ezcbt_app
    USING      (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid)
    WITH CHECK (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid);

GRANT SELECT, INSERT, DELETE ON exam_session_windows TO ezcbt_app;
GRANT SELECT, INSERT, DELETE ON exam_classes TO ezcbt_app;
