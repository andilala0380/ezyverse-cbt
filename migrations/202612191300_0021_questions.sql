-- F1-05.2: soal enam tipe dalam paket (PRD QB-03, QB-07, QB-12, 8; Q-126 opsi a).
--
-- `sort_order` soal baru = maksimum `sort_order` paket (termasuk soal terhapus) + 1, diambil setelah
-- baris paket dikunci `FOR UPDATE`, sehingga pembuatan bersamaan menunggu dan tidak bentrok;
-- `questions_sort_order_key` menjadi pagar terakhir. Menyunting tidak pernah mengubah `sort_order`,
-- dan soal yang dihapus meninggalkan celah, sehingga urutan soal tetap stabil. Nomor soal dihitung
-- saat dibaca: posisi di antara soal yang belum dihapus.
CREATE TABLE questions (
    tenant_id    uuid         NOT NULL REFERENCES tenants (id),
    id           uuid         NOT NULL,
    package_id   uuid         NOT NULL,
    type         text         NOT NULL CONSTRAINT questions_type_check
                                  CHECK (type IN ('multiple_choice', 'complex_multiple_choice',
                                                  'true_false', 'multiple_true_false', 'matching',
                                                  'essay')),
    -- Markdown; media dirujuk sebagai `media:{media_id}`, bukan URL mentah (BE §14).
    content      text         NOT NULL CONSTRAINT questions_content_check
                                  CHECK (char_length(content) BETWEEN 1 AND 50000),
    -- Pembahasan atau rubrik (Markdown).
    explanation  text         CONSTRAINT questions_explanation_check
                                  CHECK (char_length(explanation) BETWEEN 1 AND 50000),
    weight       numeric(6,2) NOT NULL DEFAULT 1 CONSTRAINT questions_weight_check
                                  CHECK (weight > 0),
    sort_order   integer      NOT NULL CONSTRAINT questions_sort_order_check
                                  CHECK (sort_order > 0),
    created_by   uuid         NOT NULL,
    created_at   timestamptz  NOT NULL DEFAULT now(),
    updated_at   timestamptz  NOT NULL DEFAULT now(),
    deleted_at   timestamptz,
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT questions_sort_order_key UNIQUE (tenant_id, package_id, sort_order),
    CONSTRAINT questions_package_fkey FOREIGN KEY (tenant_id, package_id)
        REFERENCES question_packages (tenant_id, id),
    CONSTRAINT questions_created_by_fkey FOREIGN KEY (tenant_id, created_by)
        REFERENCES users (tenant_id, id)
);

-- Daftar dan penomoran soal paket yang belum dihapus.
CREATE INDEX questions_package_idx ON questions (tenant_id, package_id, sort_order)
    WHERE deleted_at IS NULL;

-- Opsi PG, PG Kompleks, dan Benar/Salah. `is_correct` tidak pernah dikirim ke siswa (SEC-001).
-- ID opsi tetap saat soal disunting karena jawaban siswa merujuknya; opsi yang dibuang dihapus
-- langsung (soal sendiri hanya soft delete).
CREATE TABLE question_options (
    tenant_id    uuid     NOT NULL REFERENCES tenants (id),
    id           uuid     NOT NULL,
    question_id  uuid     NOT NULL,
    sort_order   smallint NOT NULL CONSTRAINT question_options_sort_order_check
                              CHECK (sort_order > 0),
    content      text     NOT NULL CONSTRAINT question_options_content_check
                              CHECK (char_length(content) BETWEEN 1 AND 5000),
    is_correct   boolean  NOT NULL,
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT question_options_question_fkey FOREIGN KEY (tenant_id, question_id)
        REFERENCES questions (tenant_id, id)
);

CREATE INDEX question_options_question_idx ON question_options (tenant_id, question_id);

-- Pernyataan Benar/Salah Majemuk.
CREATE TABLE question_statements (
    tenant_id    uuid     NOT NULL REFERENCES tenants (id),
    id           uuid     NOT NULL,
    question_id  uuid     NOT NULL,
    sort_order   smallint NOT NULL CONSTRAINT question_statements_sort_order_check
                              CHECK (sort_order > 0),
    content      text     NOT NULL CONSTRAINT question_statements_content_check
                              CHECK (char_length(content) BETWEEN 1 AND 5000),
    is_true      boolean  NOT NULL,
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT question_statements_question_fkey FOREIGN KEY (tenant_id, question_id)
        REFERENCES questions (tenant_id, id)
);

CREATE INDEX question_statements_question_idx ON question_statements (tenant_id, question_id);

-- Pasangan Menjodohkan; kunci pasangan tidak pernah dikirim ke siswa (SEC-001).
CREATE TABLE question_pairs (
    tenant_id      uuid     NOT NULL REFERENCES tenants (id),
    id             uuid     NOT NULL,
    question_id    uuid     NOT NULL,
    sort_order     smallint NOT NULL CONSTRAINT question_pairs_sort_order_check
                                CHECK (sort_order > 0),
    left_content   text     NOT NULL CONSTRAINT question_pairs_left_content_check
                                CHECK (char_length(left_content) BETWEEN 1 AND 5000),
    right_content  text     NOT NULL CONSTRAINT question_pairs_right_content_check
                                CHECK (char_length(right_content) BETWEEN 1 AND 5000),
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT question_pairs_question_fkey FOREIGN KEY (tenant_id, question_id)
        REFERENCES questions (tenant_id, id)
);

CREATE INDEX question_pairs_question_idx ON question_pairs (tenant_id, question_id);

ALTER TABLE questions ENABLE ROW LEVEL SECURITY;
ALTER TABLE questions FORCE ROW LEVEL SECURITY;
ALTER TABLE question_options ENABLE ROW LEVEL SECURITY;
ALTER TABLE question_options FORCE ROW LEVEL SECURITY;
ALTER TABLE question_statements ENABLE ROW LEVEL SECURITY;
ALTER TABLE question_statements FORCE ROW LEVEL SECURITY;
ALTER TABLE question_pairs ENABLE ROW LEVEL SECURITY;
ALTER TABLE question_pairs FORCE ROW LEVEL SECURITY;

CREATE POLICY tenant_isolation ON questions
    TO ezcbt_app
    USING      (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid)
    WITH CHECK (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid);
CREATE POLICY tenant_isolation ON question_options
    TO ezcbt_app
    USING      (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid)
    WITH CHECK (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid);
CREATE POLICY tenant_isolation ON question_statements
    TO ezcbt_app
    USING      (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid)
    WITH CHECK (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid);
CREATE POLICY tenant_isolation ON question_pairs
    TO ezcbt_app
    USING      (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid)
    WITH CHECK (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid);

-- Soal hanya soft delete (BE §10.5); turunan yang dibuang saat menyunting dihapus langsung.
GRANT SELECT, INSERT, UPDATE ON questions TO ezcbt_app;
GRANT SELECT, INSERT, UPDATE, DELETE ON question_options TO ezcbt_app;
GRANT SELECT, INSERT, UPDATE, DELETE ON question_statements TO ezcbt_app;
GRANT SELECT, INSERT, UPDATE, DELETE ON question_pairs TO ezcbt_app;
