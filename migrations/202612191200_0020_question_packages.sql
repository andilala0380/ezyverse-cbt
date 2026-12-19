-- F1-05.1: paket soal (PRD QB-01, QB-02, QB-15, ABAC-02, 8; Q-125 opsi a).
--
-- Kode `MAPEL-TINGKAT-JENIS-NNN` (misalnya `BING-X-PSAT-001`) dibentuk saat paket dibuat dan tidak
-- pernah berubah: setelah dibuat hanya `name` yang boleh diubah, dan perubahan kode mapel atau jenis
-- ujian tidak ikut mengubah kode paket (Q-112). NNN diambil dari `question_package_counters` dalam
-- transaksi pembuatan paket (`INSERT ... ON CONFLICT DO UPDATE ... RETURNING`), sehingga dua
-- pembuatan bersamaan dengan awalan sama menunggu kunci baris yang sama dan mendapat nomor berbeda.
-- Nomor tidak pernah dipakai ulang, juga untuk paket yang sudah dihapus; `question_packages_code_key`
-- menjadi pagar terakhir.
CREATE TABLE question_packages (
    tenant_id     uuid        NOT NULL REFERENCES tenants (id),
    id            uuid        NOT NULL,
    code          text        NOT NULL CONSTRAINT question_packages_code_check
                                  CHECK (code ~ '^[A-Z0-9]{1,10}-[IVX]{1,4}-[A-Z0-9]{1,10}-[0-9]{3,}$'),
    name          text        NOT NULL CONSTRAINT question_packages_name_check
                                  CHECK (name = btrim(name) AND char_length(name) BETWEEN 1 AND 200),
    subject_id    uuid        NOT NULL,
    -- Termasuk tingkat tenant (PRD 4.6) saat dibuat; diperiksa use case seperti `classes`.
    grade_level   smallint    NOT NULL CONSTRAINT question_packages_grade_level_check
                                  CHECK (grade_level BETWEEN 1 AND 12),
    exam_type_id  uuid        NOT NULL,
    -- Pembuat dan pemilik paket (ABAC-02).
    owner_id      uuid        NOT NULL,
    created_at    timestamptz NOT NULL DEFAULT now(),
    updated_at    timestamptz NOT NULL DEFAULT now(),
    deleted_at    timestamptz,
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT question_packages_code_key UNIQUE (tenant_id, code),
    CONSTRAINT question_packages_subject_fkey FOREIGN KEY (tenant_id, subject_id)
        REFERENCES subjects (tenant_id, id),
    CONSTRAINT question_packages_exam_type_fkey FOREIGN KEY (tenant_id, exam_type_id)
        REFERENCES exam_types (tenant_id, id),
    CONSTRAINT question_packages_owner_fkey FOREIGN KEY (tenant_id, owner_id)
        REFERENCES users (tenant_id, id)
);

CREATE INDEX question_packages_owner_idx ON question_packages (tenant_id, owner_id)
    WHERE deleted_at IS NULL;
-- Penolakan hapus mapel dan jenis ujian yang masih dipakai paket (Q-125).
CREATE INDEX question_packages_subject_idx ON question_packages (tenant_id, subject_id)
    WHERE deleted_at IS NULL;
CREATE INDEX question_packages_exam_type_idx ON question_packages (tenant_id, exam_type_id)
    WHERE deleted_at IS NULL;

-- Nomor NNN terakhir per awalan `MAPEL-TINGKAT-JENIS`.
CREATE TABLE question_package_counters (
    tenant_id    uuid    NOT NULL REFERENCES tenants (id),
    prefix       text    NOT NULL CONSTRAINT question_package_counters_prefix_check
                             CHECK (prefix ~ '^[A-Z0-9]{1,10}-[IVX]{1,4}-[A-Z0-9]{1,10}$'),
    last_number  integer NOT NULL CONSTRAINT question_package_counters_last_number_check
                             CHECK (last_number > 0),
    PRIMARY KEY (tenant_id, prefix)
);

-- Berbagi paket ke guru lain dalam tenant (QB-15): `view` atau `copy` (`copy` mencakup `view`).
-- Berbagi tidak memberi hak mengubah paket (Q-125). Daftar penerima diganti utuh oleh pemilik atau
-- cabang kurikulum, sehingga barisnya dihapus langsung.
CREATE TABLE question_package_shares (
    tenant_id   uuid        NOT NULL REFERENCES tenants (id),
    package_id  uuid        NOT NULL,
    user_id     uuid        NOT NULL,
    mode        text        NOT NULL CONSTRAINT question_package_shares_mode_check
                                CHECK (mode IN ('view', 'copy')),
    created_by  uuid        NOT NULL,
    created_at  timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (tenant_id, package_id, user_id),
    CONSTRAINT question_package_shares_package_fkey FOREIGN KEY (tenant_id, package_id)
        REFERENCES question_packages (tenant_id, id),
    CONSTRAINT question_package_shares_user_fkey FOREIGN KEY (tenant_id, user_id)
        REFERENCES users (tenant_id, id),
    CONSTRAINT question_package_shares_created_by_fkey FOREIGN KEY (tenant_id, created_by)
        REFERENCES users (tenant_id, id)
);

CREATE INDEX question_package_shares_user_idx ON question_package_shares (tenant_id, user_id);

ALTER TABLE question_packages ENABLE ROW LEVEL SECURITY;
ALTER TABLE question_packages FORCE ROW LEVEL SECURITY;
ALTER TABLE question_package_counters ENABLE ROW LEVEL SECURITY;
ALTER TABLE question_package_counters FORCE ROW LEVEL SECURITY;
ALTER TABLE question_package_shares ENABLE ROW LEVEL SECURITY;
ALTER TABLE question_package_shares FORCE ROW LEVEL SECURITY;

CREATE POLICY tenant_isolation ON question_packages
    TO ezcbt_app
    USING      (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid)
    WITH CHECK (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid);
CREATE POLICY tenant_isolation ON question_package_counters
    TO ezcbt_app
    USING      (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid)
    WITH CHECK (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid);
CREATE POLICY tenant_isolation ON question_package_shares
    TO ezcbt_app
    USING      (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid)
    WITH CHECK (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid);

-- Paket hanya soft delete (BE §10.5); penghapusan permanen oleh job retensi.
GRANT SELECT, INSERT, UPDATE ON question_packages TO ezcbt_app;
GRANT SELECT, INSERT, UPDATE ON question_package_counters TO ezcbt_app;
GRANT SELECT, INSERT, DELETE ON question_package_shares TO ezcbt_app;
