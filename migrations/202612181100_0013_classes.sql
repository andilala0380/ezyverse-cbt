-- Kelas (PRD MST-04, 8; Q-111 opsi a). `class_code` disimpan sudah dinormalisasi oleh domain
-- (kapital, deret spasi atau garis bawah menjadi satu `-`), sehingga indeks unik parsial
-- `classes_code_key` membandingkan kode setelah normalisasi dan menjadi pagar bila dua pembuatan
-- berjalan bersamaan. `grade_level` diperiksa terhadap tingkat tenant (PRD 4.6) oleh aplikasi saat
-- dibuat atau diubah; CHECK di sini hanya batas mutlak 1–12.
CREATE TABLE classes (
    tenant_id    uuid        NOT NULL REFERENCES tenants (id),
    id           uuid        NOT NULL,
    class_code   text        NOT NULL CONSTRAINT classes_code_check
                                 CHECK (class_code ~ '^[A-Z0-9]+(-[A-Z0-9]+)*$'
                                        AND char_length(class_code) <= 32),
    -- NULL = tanpa jurusan; teks bebas yang sudah dipangkas.
    major        text        CONSTRAINT classes_major_check
                                 CHECK (major IS NULL
                                        OR (major = btrim(major) AND char_length(major) BETWEEN 1 AND 64)),
    grade_level  smallint    NOT NULL CHECK (grade_level BETWEEN 1 AND 12),
    created_at   timestamptz NOT NULL DEFAULT now(),
    updated_at   timestamptz NOT NULL DEFAULT now(),
    deleted_at   timestamptz,
    PRIMARY KEY (tenant_id, id)
);

CREATE UNIQUE INDEX classes_code_key
    ON classes (tenant_id, class_code) WHERE deleted_at IS NULL;

ALTER TABLE classes ENABLE ROW LEVEL SECURITY;
ALTER TABLE classes FORCE ROW LEVEL SECURITY;

CREATE POLICY tenant_isolation ON classes
    TO ezcbt_app
    USING      (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid)
    WITH CHECK (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid);

-- Hapus hanya soft delete (BE §10.5); penghapusan permanen oleh job retensi atau pengakhiran tenant.
GRANT SELECT, INSERT, UPDATE ON classes TO ezcbt_app;
