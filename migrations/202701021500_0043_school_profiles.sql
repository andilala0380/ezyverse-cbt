-- F3-08.1: profil sekolah dan kepala sekolah (PRD SET-01, 8; BE §14; Q-184 opsi a).

-- Tanda tangan atau stempel kepala sekolah disimpan di `tenants/{tenant_id}/signatures/…`.
ALTER TABLE media_assets DROP CONSTRAINT media_assets_category_check;
ALTER TABLE media_assets ADD CONSTRAINT media_assets_category_check
    CHECK (category IN ('media', 'photos', 'signatures'));
ALTER TABLE media_assets ADD CONSTRAINT media_assets_signature_kind_check
    CHECK (category <> 'signatures' OR kind = 'image');

-- Paling banyak satu baris per sekolah; belum ada baris = belum pernah diisi.
CREATE TABLE school_profiles (
    tenant_id           uuid         PRIMARY KEY REFERENCES tenants (id),
    -- Nama di kop; NULL = mengikuti `tenants.name`.
    name                text         CONSTRAINT school_profiles_name_check
                                     CHECK (btrim(name) <> '' AND char_length(name) <= 200),
    -- Teks kosong = belum diisi.
    address             text         NOT NULL DEFAULT ''
                                     CONSTRAINT school_profiles_address_check
                                     CHECK (char_length(address) <= 300),
    city                text         NOT NULL DEFAULT ''
                                     CONSTRAINT school_profiles_city_check
                                     CHECK (char_length(city) <= 100),
    phone               text         NOT NULL DEFAULT ''
                                     CONSTRAINT school_profiles_phone_check
                                     CHECK (char_length(phone) <= 30),
    principal_name      text         NOT NULL DEFAULT ''
                                     CONSTRAINT school_profiles_principal_name_check
                                     CHECK (char_length(principal_name) <= 150),
    principal_nip       text         NOT NULL DEFAULT ''
                                     CONSTRAINT school_profiles_principal_nip_check
                                     CHECK (char_length(principal_nip) <= 30),
    logo_asset_id       uuid,
    signature_asset_id  uuid,
    created_at          timestamptz  NOT NULL DEFAULT now(),
    updated_at          timestamptz  NOT NULL DEFAULT now(),
    CONSTRAINT school_profiles_logo_fkey FOREIGN KEY (tenant_id, logo_asset_id)
        REFERENCES media_assets (tenant_id, id),
    CONSTRAINT school_profiles_signature_fkey FOREIGN KEY (tenant_id, signature_asset_id)
        REFERENCES media_assets (tenant_id, id)
);

ALTER TABLE school_profiles ENABLE ROW LEVEL SECURITY;
ALTER TABLE school_profiles FORCE ROW LEVEL SECURITY;

CREATE POLICY tenant_isolation ON school_profiles
    TO ezcbt_app
    USING      (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid)
    WITH CHECK (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid);

GRANT SELECT, INSERT, UPDATE ON school_profiles TO ezcbt_app;
