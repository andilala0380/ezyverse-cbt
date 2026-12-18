-- F1-04.1: catatan media soal (PRD QB-06; BE §14; Q-116). Objek disimpan di object storage pada
-- `storage_key`; baris ini dibuat setelah objek tersimpan, dan objek dihapus bila baris gagal dibuat.
CREATE TABLE media_assets (
    tenant_id      uuid        NOT NULL REFERENCES tenants (id),
    id             uuid        NOT NULL,
    kind           text        NOT NULL CONSTRAINT media_assets_kind_check
                                   CHECK (kind IN ('image', 'audio', 'video')),
    -- Ditentukan dari magic bytes, bukan dari nama berkas atau header klien.
    content_type   text        NOT NULL,
    ext            text        NOT NULL CONSTRAINT media_assets_ext_check CHECK (ext ~ '^[a-z0-9]+$'),
    size_bytes     bigint      NOT NULL CONSTRAINT media_assets_size_bytes_check
                                   CHECK (size_bytes > 0 AND size_bytes <= 104857600),
    storage_key    text        NOT NULL CONSTRAINT media_assets_storage_key_check
                                   CHECK (storage_key = 'tenants/' || tenant_id || '/media/' || id || '.' || ext),
    -- Hanya untuk tampilan; tidak pernah dipakai sebagai nama objek.
    original_name  text        CONSTRAINT media_assets_original_name_check
                                   CHECK (original_name = btrim(original_name)
                                          AND char_length(original_name) BETWEEN 1 AND 255),
    created_by     uuid        NOT NULL,
    created_at     timestamptz NOT NULL DEFAULT now(),
    deleted_at     timestamptz,
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT media_assets_created_by_fkey FOREIGN KEY (tenant_id, created_by)
        REFERENCES users (tenant_id, id)
);

ALTER TABLE media_assets ENABLE ROW LEVEL SECURITY;
ALTER TABLE media_assets FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation ON media_assets
    TO ezcbt_app
    USING      (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid)
    WITH CHECK (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid);

-- Hapus hanya soft delete (BE §10.5); objek dan baris dihapus permanen oleh job retensi.
GRANT SELECT, INSERT ON media_assets TO ezcbt_app;
