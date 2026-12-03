-- F0-05: skema platform (BE §5.5, §5.7; PRD 4; Q-021, Q-022, Q-023).
-- Hak akses eksplisit per tabel (Q-019). Tidak ada DELETE: penghapusan tenant permanen
-- ditangani job retensi (PRD 4.4) di tugasnya sendiri.

-- Organisasi (yayasan/dinas) di atas tenant, opsional (PRD 4.1). Kolom minimal (Q-021).
CREATE TABLE organizations (
    id          uuid PRIMARY KEY,
    name        text NOT NULL CHECK (btrim(name) <> ''),
    created_at  timestamptz NOT NULL DEFAULT now(),
    updated_at  timestamptz NOT NULL DEFAULT now()
);

-- Paket (PRD 4.5). NULL pada batas berarti "sesuai kontrak". Nilai paket adalah data, bukan kode.
CREATE TABLE plans (
    id                          uuid PRIMARY KEY,
    code                        text NOT NULL CONSTRAINT plans_code_key UNIQUE
                                     CHECK (code ~ '^[a-z][a-z0-9_]*$'),
    name                        text NOT NULL CHECK (btrim(name) <> ''),
    concurrent_participant_pct  smallint CHECK (concurrent_participant_pct BETWEEN 1 AND 100),
    storage_bytes               bigint CHECK (storage_bytes > 0),
    ai_platform_quota_monthly   integer CHECK (ai_platform_quota_monthly >= 0),
    custom_domain_allowed       boolean NOT NULL,
    dedicated_db_allowed        boolean NOT NULL,
    created_at                  timestamptz NOT NULL DEFAULT now(),
    updated_at                  timestamptz NOT NULL DEFAULT now()
);

-- Angka usulan PRD 4.5 (penyimpanan dalam GiB).
INSERT INTO plans (id, code, name, concurrent_participant_pct, storage_bytes,
                   ai_platform_quota_monthly, custom_domain_allowed, dedicated_db_allowed)
VALUES
    ('0193a000-0000-7000-8000-000000000001', 'starter', 'Starter', 60, 10737418240, 2000, false, false),
    ('0193a000-0000-7000-8000-000000000002', 'pro', 'Pro', 100, 53687091200, 10000, true, false),
    ('0193a000-0000-7000-8000-000000000003', 'enterprise', 'Enterprise', NULL, NULL, NULL, true, true);

-- Tenant = satu sekolah ber-NPSN (PRD 4; kolom BE §5.5).
CREATE TABLE tenants (
    id               uuid PRIMARY KEY,
    -- Label subdomain DNS: {slug}.goschool.id (PRD 4.3).
    slug             text NOT NULL CONSTRAINT tenants_slug_key UNIQUE
                          CHECK (slug ~ '^[a-z0-9]([a-z0-9-]{0,61}[a-z0-9])?$'),
    -- Kunci pemetaan antar-produk (BE §5.7).
    npsn             text NOT NULL CONSTRAINT tenants_npsn_key UNIQUE CHECK (npsn ~ '^[0-9A-Z]{8}$'),
    name             text NOT NULL CHECK (btrim(name) <> ''),
    status           text NOT NULL DEFAULT 'trial'
                          CHECK (status IN ('trial', 'active', 'suspended', 'terminated')),
    -- WIB, WITA, WIT (PRD 4.4).
    timezone         text NOT NULL CHECK (timezone IN ('Asia/Jakarta', 'Asia/Makassar', 'Asia/Jayapura')),
    education_level  text NOT NULL CHECK (education_level IN ('sd', 'smp', 'sma', 'smk')),
    plan_id          uuid NOT NULL REFERENCES plans (id),
    organization_id  uuid REFERENCES organizations (id),
    -- DEK per tenant dibungkus KEK (BE §8.6), wajib sejak awal (Q-023).
    dek_wrapped      bytea NOT NULL,
    dek_kek_version  integer NOT NULL CHECK (dek_kek_version >= 0),
    external_refs    jsonb NOT NULL DEFAULT '{}' CHECK (jsonb_typeof(external_refs) = 'object'),
    authz_epoch      bigint NOT NULL DEFAULT 0,
    created_at       timestamptz NOT NULL DEFAULT now(),
    updated_at       timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX tenants_plan_id_idx ON tenants (plan_id);
CREATE INDEX tenants_organization_id_idx ON tenants (organization_id) WHERE organization_id IS NOT NULL;

-- Host → tenant (PRD 4.3, BE §5.2). Host unik global, disimpan huruf kecil.
CREATE TABLE tenant_domains (
    host         text CONSTRAINT tenant_domains_pkey PRIMARY KEY
                      CHECK (host = lower(host) AND host ~ '^[a-z0-9]([a-z0-9.-]{0,251}[a-z0-9])?$'),
    tenant_id    uuid NOT NULL REFERENCES tenants (id),
    kind         text NOT NULL CHECK (kind IN ('subdomain', 'custom')),
    -- Verifikasi DNS domain kustom (PLT-07); NULL = belum diverifikasi.
    verified_at  timestamptz,
    created_at   timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX tenant_domains_tenant_id_idx ON tenant_domains (tenant_id);

-- Pengaturan per tenant (PRD 4.6, Q-022). Tabel tenant: satu baris per tenant, sehingga
-- tenant_id sendiri menjadi primary key; RLS mengikuti templat BE §5.3.
CREATE TABLE tenant_settings (
    tenant_id                          uuid PRIMARY KEY REFERENCES tenants (id),
    strike_limit                       smallint NOT NULL DEFAULT 5 CHECK (strike_limit >= 1),
    answer_grace_minutes               smallint NOT NULL DEFAULT 5 CHECK (answer_grace_minutes >= 0),
    auto_submit_expired                boolean NOT NULL DEFAULT false,
    proctor_scope                      text NOT NULL DEFAULT 'all'
                                            CHECK (proctor_scope IN ('all', 'assigned_only')),
    -- ABAC-06 dan ABAC-08 (angka usulan PRD 3.5).
    proctor_assignment_before_minutes  smallint NOT NULL DEFAULT 30
                                            CHECK (proctor_assignment_before_minutes >= 0),
    proctor_assignment_after_minutes   smallint NOT NULL DEFAULT 60
                                            CHECK (proctor_assignment_after_minutes >= 0),
    mfa_max_age_minutes                smallint NOT NULL DEFAULT 15 CHECK (mfa_max_age_minutes >= 1),
    religions                          text[] NOT NULL
                                            DEFAULT ARRAY['Islam', 'Kristen', 'Katolik', 'Hindu', 'Buddha', 'Konghucu']
                                            CHECK (cardinality(religions) >= 1
                                                   AND array_position(religions, NULL) IS NULL),
    default_kkm                        smallint NOT NULL DEFAULT 75 CHECK (default_kkm BETWEEN 0 AND 100),
    -- NULL = mengikuti jenjang: SD 1–6, SMP 7–9, SMA/SMK 10–12 (PRD 4.6).
    grade_levels                       smallint[]
                                            CHECK (grade_levels IS NULL
                                                   OR (cardinality(grade_levels) >= 1
                                                       AND grade_levels <@ ARRAY[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12]::smallint[])),
    ui_language                        text NOT NULL DEFAULT 'id' CHECK (ui_language IN ('id', 'en')),
    -- NULL = kuota AI platform (PRD 4.5).
    ai_provider                        text CHECK (ai_provider IN ('gemini', 'openai', 'anthropic')),
    accent_color                       text CHECK (accent_color ~ '^#[0-9a-f]{6}$'),
    -- settings_version di TenantCtx (BE §5.2).
    version                            bigint NOT NULL DEFAULT 0,
    created_at                         timestamptz NOT NULL DEFAULT now(),
    updated_at                         timestamptz NOT NULL DEFAULT now()
);

ALTER TABLE tenant_settings ENABLE ROW LEVEL SECURITY;
ALTER TABLE tenant_settings FORCE ROW LEVEL SECURITY;

CREATE POLICY tenant_isolation ON tenant_settings
    TO ezcbt_app
    USING      (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid)
    WITH CHECK (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid);

-- Hak akses (BE §5.1, Q-019).
GRANT SELECT, INSERT, UPDATE ON organizations, plans, tenants, tenant_domains TO ezcbt_platform;
GRANT SELECT ON tenants, tenant_domains, plans TO ezcbt_app;
GRANT SELECT, INSERT, UPDATE ON tenant_settings TO ezcbt_app;
