-- Tahun ajaran sebagai entitas (PRD MST-07, 8; Q-110 opsi a). Tepat satu tahun ajaran aktif per
-- tenant setelah tenant punya tahun ajaran: tahun pertama otomatis aktif, mengaktifkan satu tahun
-- menonaktifkan yang lain dalam transaksi yang sama, dan tahun aktif tidak dapat dinonaktifkan
-- atau dihapus. Indeks unik parsial `academic_years_active_key` menjadi pagar terakhir bila dua
-- aktivasi berjalan bersamaan.
CREATE TABLE academic_years (
    tenant_id   uuid        NOT NULL REFERENCES tenants (id),
    id          uuid        NOT NULL,
    -- `YYYY/YYYY`, tahun kedua = tahun pertama + 1 (diperiksa domain).
    name        text        NOT NULL CHECK (name ~ '^[0-9]{4}/[0-9]{4}$'),
    start_date  date        NOT NULL,
    end_date    date        NOT NULL,
    is_active   boolean     NOT NULL DEFAULT false,
    created_at  timestamptz NOT NULL DEFAULT now(),
    updated_at  timestamptz NOT NULL DEFAULT now(),
    deleted_at  timestamptz,
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT academic_years_period_check CHECK (start_date < end_date),
    CONSTRAINT academic_years_deleted_inactive_check CHECK (deleted_at IS NULL OR NOT is_active)
);

CREATE UNIQUE INDEX academic_years_name_key
    ON academic_years (tenant_id, name) WHERE deleted_at IS NULL;
CREATE UNIQUE INDEX academic_years_active_key
    ON academic_years (tenant_id) WHERE is_active AND deleted_at IS NULL;

ALTER TABLE academic_years ENABLE ROW LEVEL SECURITY;
ALTER TABLE academic_years FORCE ROW LEVEL SECURITY;

CREATE POLICY tenant_isolation ON academic_years
    TO ezcbt_app
    USING      (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid)
    WITH CHECK (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid);

-- Hapus hanya soft delete (BE §10.5); penghapusan permanen oleh job retensi atau pengakhiran tenant.
GRANT SELECT, INSERT, UPDATE ON academic_years TO ezcbt_app;
