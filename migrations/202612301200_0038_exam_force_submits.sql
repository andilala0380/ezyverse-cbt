-- F2-03.4: ujian yang dikumpulkan bukan oleh siswanya (PRD PRC-07, PRC-10, PRC-12, 8; BE §12;
-- Q-168 opsi a, ADR-0031).
CREATE TABLE exam_force_submits (
    tenant_id        uuid         NOT NULL REFERENCES tenants (id),
    id               uuid         NOT NULL,
    created_at       timestamptz  NOT NULL DEFAULT now(),
    exam_id          uuid         NOT NULL,
    participant_id   uuid         NOT NULL,
    actor_type       text         NOT NULL
                                  CONSTRAINT exam_force_submits_actor_type_check
                                  CHECK (actor_type IN ('staff', 'system')),
    -- Wajib untuk `staff`, kosong untuk `system`.
    actor_id         uuid,
    previous_status  text         NOT NULL
                                  CONSTRAINT exam_force_submits_previous_status_check
                                  CHECK (previous_status IN ('berlangsung', 'diblokir')),
    -- Hanya untuk `system`.
    reason           text         CONSTRAINT exam_force_submits_reason_check
                                  CHECK (reason IN ('time_over')),
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT exam_force_submits_actor_check
        CHECK ((actor_type = 'staff') = (actor_id IS NOT NULL)),
    CONSTRAINT exam_force_submits_exam_fkey FOREIGN KEY (tenant_id, exam_id)
        REFERENCES exams (tenant_id, id),
    CONSTRAINT exam_force_submits_participant_fkey FOREIGN KEY (tenant_id, participant_id)
        REFERENCES exam_participants (tenant_id, id),
    CONSTRAINT exam_force_submits_actor_fkey FOREIGN KEY (tenant_id, actor_id)
        REFERENCES users (tenant_id, id)
);

CREATE INDEX exam_force_submits_exam_idx ON exam_force_submits (tenant_id, exam_id, created_at);

ALTER TABLE exam_force_submits ENABLE ROW LEVEL SECURITY;
ALTER TABLE exam_force_submits FORCE ROW LEVEL SECURITY;

CREATE POLICY tenant_isolation ON exam_force_submits
    TO ezcbt_app
    USING      (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid)
    WITH CHECK (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid);

-- Catatan pengumpulan tidak bisa diubah atau dihapus aplikasi.
GRANT SELECT, INSERT ON exam_force_submits TO ezcbt_app;
