-- F1-05.3: wacana multimedia milik satu paket soal (PRD QB-05, 8; Q-127 opsi a).
--
-- Gambar, audio, dan video dirujuk `media:{media_id}` di Markdown, bukan URL mentah (BE §14); lebar
-- gambar ditulis di Markdown (`![alt|lebar](media:{id})`). Wacana hanya soft delete; wacana yang
-- masih dipakai soal yang belum dihapus tidak boleh dihapus (diperiksa adapter dengan mengunci
-- baris wacana).
CREATE TABLE passages (
    tenant_id    uuid         NOT NULL REFERENCES tenants (id),
    id           uuid         NOT NULL,
    package_id   uuid         NOT NULL,
    title        text         NOT NULL CONSTRAINT passages_title_check
                                  CHECK (char_length(title) BETWEEN 1 AND 200),
    content      text         NOT NULL CONSTRAINT passages_content_check
                                  CHECK (char_length(content) BETWEEN 1 AND 50000),
    created_by   uuid         NOT NULL,
    created_at   timestamptz  NOT NULL DEFAULT now(),
    updated_at   timestamptz  NOT NULL DEFAULT now(),
    deleted_at   timestamptz,
    PRIMARY KEY (tenant_id, id),
    -- Sasaran FK `questions_passage_fkey`: wacana soal harus milik paket yang sama.
    CONSTRAINT passages_package_id_key UNIQUE (tenant_id, package_id, id),
    CONSTRAINT passages_package_fkey FOREIGN KEY (tenant_id, package_id)
        REFERENCES question_packages (tenant_id, id),
    CONSTRAINT passages_created_by_fkey FOREIGN KEY (tenant_id, created_by)
        REFERENCES users (tenant_id, id)
);

-- Daftar wacana paket yang belum dihapus.
CREATE INDEX passages_package_idx ON passages (tenant_id, package_id, created_at, id)
    WHERE deleted_at IS NULL;

ALTER TABLE passages ENABLE ROW LEVEL SECURITY;
ALTER TABLE passages FORCE ROW LEVEL SECURITY;

CREATE POLICY tenant_isolation ON passages
    TO ezcbt_app
    USING      (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid)
    WITH CHECK (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid);

GRANT SELECT, INSERT, UPDATE ON passages TO ezcbt_app;

-- Wacana soal (Q-126, Q-127): opsional; FK komposit memastikan wacana milik paket soal itu.
ALTER TABLE questions ADD COLUMN passage_id uuid;
ALTER TABLE questions ADD CONSTRAINT questions_passage_fkey
    FOREIGN KEY (tenant_id, package_id, passage_id)
    REFERENCES passages (tenant_id, package_id, id);

-- Pemeriksaan "wacana masih dipakai" saat menghapus wacana.
CREATE INDEX questions_passage_idx ON questions (tenant_id, passage_id)
    WHERE passage_id IS NOT NULL AND deleted_at IS NULL;
