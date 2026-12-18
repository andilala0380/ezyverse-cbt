-- Mata pelajaran dan jenis ujian (PRD MST-09, 8; Q-112 opsi a). `code` masuk kode paket soal
-- `MAPEL-TINGKAT-JENIS-NNN` (QB-01), sehingga hanya `A–Z` dan `0–9` tanpa `-`; disimpan sudah
-- dikapitalkan oleh domain, dan indeks unik parsial `*_code_key` menjadi pagar bila dua pembuatan
-- berjalan bersamaan. Kode boleh diubah; kode paket yang sudah terbentuk tidak ikut berubah.
CREATE TABLE subjects (
    tenant_id   uuid        NOT NULL REFERENCES tenants (id),
    id          uuid        NOT NULL,
    code        text        NOT NULL CONSTRAINT subjects_code_check CHECK (code ~ '^[A-Z0-9]{1,10}$'),
    name        text        NOT NULL CONSTRAINT subjects_name_check
                                CHECK (name = btrim(name) AND char_length(name) BETWEEN 1 AND 100),
    created_at  timestamptz NOT NULL DEFAULT now(),
    updated_at  timestamptz NOT NULL DEFAULT now(),
    deleted_at  timestamptz,
    PRIMARY KEY (tenant_id, id)
);

CREATE UNIQUE INDEX subjects_code_key ON subjects (tenant_id, code) WHERE deleted_at IS NULL;

CREATE TABLE exam_types (
    tenant_id   uuid        NOT NULL REFERENCES tenants (id),
    id          uuid        NOT NULL,
    code        text        NOT NULL CONSTRAINT exam_types_code_check CHECK (code ~ '^[A-Z0-9]{1,10}$'),
    name        text        NOT NULL CONSTRAINT exam_types_name_check
                                CHECK (name = btrim(name) AND char_length(name) BETWEEN 1 AND 100),
    created_at  timestamptz NOT NULL DEFAULT now(),
    updated_at  timestamptz NOT NULL DEFAULT now(),
    deleted_at  timestamptz,
    PRIMARY KEY (tenant_id, id)
);

CREATE UNIQUE INDEX exam_types_code_key ON exam_types (tenant_id, code) WHERE deleted_at IS NULL;

ALTER TABLE subjects ENABLE ROW LEVEL SECURITY;
ALTER TABLE subjects FORCE ROW LEVEL SECURITY;
ALTER TABLE exam_types ENABLE ROW LEVEL SECURITY;
ALTER TABLE exam_types FORCE ROW LEVEL SECURITY;

CREATE POLICY tenant_isolation ON subjects
    TO ezcbt_app
    USING      (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid)
    WITH CHECK (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid);

CREATE POLICY tenant_isolation ON exam_types
    TO ezcbt_app
    USING      (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid)
    WITH CHECK (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid);

-- Hapus hanya soft delete (BE §10.5); penghapusan permanen oleh job retensi atau pengakhiran tenant.
GRANT SELECT, INSERT, UPDATE ON subjects, exam_types TO ezcbt_app;
