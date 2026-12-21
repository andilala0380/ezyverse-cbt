-- F1-08.1: ujian dengan paket soal dari bank, kartu pengaturan, dan token (PRD EXM-01..03, 8;
-- Q-128 opsi a).
--
-- Mapel dan jenis ujian sama dengan paketnya (diperiksa use case; mapel dan jenis paket tidak
-- dapat diubah). `religion_filter` dan `late_cut` ditambahkan F1-08.2, `kind` dan
-- `parent_exam_id` F3-07. Ujian hanya soft delete.
CREATE TABLE exams (
    tenant_id          uuid         NOT NULL REFERENCES tenants (id),
    id                 uuid         NOT NULL,
    title              text         NOT NULL CONSTRAINT exams_title_check
                                        CHECK (char_length(title) BETWEEN 1 AND 200),
    subject_id         uuid         NOT NULL,
    exam_type_id       uuid         NOT NULL,
    package_id         uuid         NOT NULL,
    duration_minutes   integer      NOT NULL CONSTRAINT exams_duration_minutes_check
                                        CHECK (duration_minutes BETWEEN 1 AND 1440),
    kkm                smallint     NOT NULL CONSTRAINT exams_kkm_check
                                        CHECK (kkm BETWEEN 0 AND 100),
    shuffle_questions  boolean      NOT NULL DEFAULT false,
    shuffle_options    boolean      NOT NULL DEFAULT false,
    show_score         boolean      NOT NULL DEFAULT false,
    -- false = token dikirim ke daftar ujian siswa (EXM-03).
    hide_token         boolean      NOT NULL DEFAULT false,
    -- 6 digit dari CSPRNG; tidak harus unik.
    token              text         NOT NULL CONSTRAINT exams_token_check
                                        CHECK (token ~ '^[0-9]{6}$'),
    created_by         uuid         NOT NULL,
    created_at         timestamptz  NOT NULL DEFAULT now(),
    updated_at         timestamptz  NOT NULL DEFAULT now(),
    deleted_at         timestamptz,
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT exams_subject_fkey FOREIGN KEY (tenant_id, subject_id)
        REFERENCES subjects (tenant_id, id),
    CONSTRAINT exams_exam_type_fkey FOREIGN KEY (tenant_id, exam_type_id)
        REFERENCES exam_types (tenant_id, id),
    CONSTRAINT exams_package_fkey FOREIGN KEY (tenant_id, package_id)
        REFERENCES question_packages (tenant_id, id),
    CONSTRAINT exams_created_by_fkey FOREIGN KEY (tenant_id, created_by)
        REFERENCES users (tenant_id, id)
);

-- Daftar ujian yang belum dihapus.
CREATE INDEX exams_created_idx ON exams (tenant_id, created_at, id) WHERE deleted_at IS NULL;
-- Pemeriksaan "paket masih dipakai" dan sinkronisasi `exam_questions` dari paket.
CREATE INDEX exams_package_idx ON exams (tenant_id, package_id) WHERE deleted_at IS NULL;

ALTER TABLE exams ENABLE ROW LEVEL SECURITY;
ALTER TABLE exams FORCE ROW LEVEL SECURITY;

CREATE POLICY tenant_isolation ON exams
    TO ezcbt_app
    USING      (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid)
    WITH CHECK (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid);

GRANT SELECT, INSERT, UPDATE ON exams TO ezcbt_app;

-- Daftar soal ujian: seluruh soal paket yang belum dihapus dengan urutan paket. Diisi saat ujian
-- dibuat atau paketnya diganti, dan disinkron saat soal ditambah atau dihapus dari paket (Q-128).
CREATE TABLE exam_questions (
    tenant_id    uuid     NOT NULL REFERENCES tenants (id),
    exam_id      uuid     NOT NULL,
    question_id  uuid     NOT NULL,
    -- `questions.sort_order` saat soal masuk ujian.
    sort_order   integer  NOT NULL CONSTRAINT exam_questions_sort_order_check
                              CHECK (sort_order > 0),
    PRIMARY KEY (tenant_id, exam_id, question_id),
    CONSTRAINT exam_questions_exam_fkey FOREIGN KEY (tenant_id, exam_id)
        REFERENCES exams (tenant_id, id),
    CONSTRAINT exam_questions_question_fkey FOREIGN KEY (tenant_id, question_id)
        REFERENCES questions (tenant_id, id)
);

-- Soal yang dihapus dikeluarkan dari semua ujian yang memuatnya.
CREATE INDEX exam_questions_question_idx ON exam_questions (tenant_id, question_id);

ALTER TABLE exam_questions ENABLE ROW LEVEL SECURITY;
ALTER TABLE exam_questions FORCE ROW LEVEL SECURITY;

CREATE POLICY tenant_isolation ON exam_questions
    TO ezcbt_app
    USING      (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid)
    WITH CHECK (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid);

GRANT SELECT, INSERT, DELETE ON exam_questions TO ezcbt_app;
