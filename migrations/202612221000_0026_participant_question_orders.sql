-- F1-11.1: urutan soal dan opsi per peserta (PRD 8, STU-04, EXM-03/04; BE §13.1; Q-131 opsi a).
--
-- Dibuat sekali pada `start` pertama, dalam transaksi yang sama dengan perpindahan status, dari
-- `exam_questions` saat itu, sehingga sama di perangkat mana pun. Tidak dibuat ulang oleh Keluarkan
-- atau Buka Kembali, dan tidak pernah diubah (app hanya SELECT, INSERT).
CREATE TABLE participant_question_orders (
    tenant_id       uuid     NOT NULL REFERENCES tenants (id),
    participant_id  uuid     NOT NULL,
    question_id     uuid     NOT NULL,
    -- Mulai dari 1; acak bila `exams.shuffle_questions`, selain itu urut `exam_questions.sort_order`.
    position        integer  NOT NULL CONSTRAINT participant_question_orders_position_check
                                 CHECK (position > 0),
    -- Opsi PG dan PG Kompleks (acak bila `exams.shuffle_options`) atau Benar-Salah (urut
    -- `sort_order`); kosong untuk tipe lain.
    option_ids      uuid[]   NOT NULL DEFAULT '{}',
    -- Urutan sisi kanan menjodohkan, selalu acak; kosong untuk tipe lain.
    pair_ids        uuid[]   NOT NULL DEFAULT '{}',
    PRIMARY KEY (tenant_id, participant_id, question_id),
    CONSTRAINT participant_question_orders_position_key UNIQUE (tenant_id, participant_id, position),
    CONSTRAINT participant_question_orders_participant_fkey FOREIGN KEY (tenant_id, participant_id)
        REFERENCES exam_participants (tenant_id, id),
    CONSTRAINT participant_question_orders_question_fkey FOREIGN KEY (tenant_id, question_id)
        REFERENCES questions (tenant_id, id)
);

ALTER TABLE participant_question_orders ENABLE ROW LEVEL SECURITY;
ALTER TABLE participant_question_orders FORCE ROW LEVEL SECURITY;

CREATE POLICY tenant_isolation ON participant_question_orders
    TO ezcbt_app
    USING      (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid)
    WITH CHECK (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid);

GRANT SELECT, INSERT ON participant_question_orders TO ezcbt_app;
