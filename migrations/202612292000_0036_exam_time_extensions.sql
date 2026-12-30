-- F2-03.2: tambahan waktu ujian (PRD PRC-04, PRC-12, STU-10, 8; BE §13.2; Q-166 opsi a, ADR-0029).

-- Tambahan untuk satu peserta, atau untuk semua siswa satu sesi ujian (juga yang belum mulai).
CREATE TABLE exam_time_extensions (
    tenant_id        uuid         NOT NULL REFERENCES tenants (id),
    id               uuid         NOT NULL,
    created_at       timestamptz  NOT NULL DEFAULT now(),
    exam_id          uuid         NOT NULL,
    session_slot_id  uuid,
    participant_id   uuid,
    minutes          integer      NOT NULL
                                  CONSTRAINT exam_time_extensions_minutes_check
                                  CHECK (minutes BETWEEN 1 AND 120),
    reason           text         CONSTRAINT exam_time_extensions_reason_check
                                  CHECK (char_length(reason) BETWEEN 1 AND 200),
    -- Staf pelaku (PRC-12).
    created_by       uuid         NOT NULL,
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT exam_time_extensions_target_check
        CHECK (num_nonnulls(session_slot_id, participant_id) = 1),
    CONSTRAINT exam_time_extensions_exam_fkey FOREIGN KEY (tenant_id, exam_id)
        REFERENCES exams (tenant_id, id),
    -- Ke sesinya, bukan ke `exam_session_windows`: jadwal ditulis ulang tiap ujian disimpan.
    CONSTRAINT exam_time_extensions_slot_fkey FOREIGN KEY (tenant_id, session_slot_id)
        REFERENCES exam_session_slots (tenant_id, id),
    CONSTRAINT exam_time_extensions_participant_fkey FOREIGN KEY (tenant_id, participant_id)
        REFERENCES exam_participants (tenant_id, id),
    CONSTRAINT exam_time_extensions_created_by_fkey FOREIGN KEY (tenant_id, created_by)
        REFERENCES users (tenant_id, id)
);

CREATE INDEX exam_time_extensions_exam_idx ON exam_time_extensions (tenant_id, exam_id);

ALTER TABLE exam_time_extensions ENABLE ROW LEVEL SECURITY;
ALTER TABLE exam_time_extensions FORCE ROW LEVEL SECURITY;

CREATE POLICY tenant_isolation ON exam_time_extensions
    TO ezcbt_app
    USING      (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid)
    WITH CHECK (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid);

-- Tambahan waktu tidak bisa diubah atau dihapus aplikasi.
GRANT SELECT, INSERT ON exam_time_extensions TO ezcbt_app;

-- Σ extensions (BE §13.2) dalam menit bagi siswa sesi `p_slot`: milik sesinya ditambah miliknya
-- sendiri. `p_participant` NULL bila ia belum punya baris peserta.
CREATE FUNCTION exam_extension_minutes(p_tenant uuid, p_exam uuid, p_slot uuid, p_participant uuid)
RETURNS integer
LANGUAGE sql
STABLE
SET search_path = pg_catalog, pg_temp
AS $$
    SELECT COALESCE(sum(x.minutes), 0)::integer
      FROM public.exam_time_extensions x
     WHERE x.tenant_id = p_tenant
       AND x.exam_id = p_exam
       AND (x.session_slot_id = p_slot OR x.participant_id = p_participant)
$$;

REVOKE ALL ON FUNCTION exam_extension_minutes(uuid, uuid, uuid, uuid) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION exam_extension_minutes(uuid, uuid, uuid, uuid) TO ezcbt_app;
