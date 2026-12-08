-- Otorisasi Cedar (BE §9.6–9.8, §10.4, §12; PRD 3.6, 3.8; Q-047, Q-063, Q-064, Q-069).

-- Mode kebijakan per tenant (BE §9.7). Baris tidak ada = mode bawaan policies/defaults.toml.
-- Kebijakan terkunci (ABAC-01 s.d. 04) selalu enforce, apa pun isi tabel ini. version dinaikkan
-- setiap perubahan; PolicySet tenant dibangun ulang lewat authz_epoch.
CREATE TABLE authz_policies (
    tenant_id  uuid NOT NULL REFERENCES tenants (id),
    policy_id  text NOT NULL CHECK (policy_id ~ '^[A-Z][A-Z0-9]*(-[A-Z0-9]+)*$'),
    mode       text NOT NULL CHECK (mode IN ('off', 'shadow', 'enforce')),
    params     jsonb NOT NULL DEFAULT '{}' CHECK (jsonb_typeof(params) = 'object'),
    version    integer NOT NULL DEFAULT 1 CHECK (version >= 1),
    PRIMARY KEY (tenant_id, policy_id)
);

ALTER TABLE authz_policies ENABLE ROW LEVEL SECURITY;
ALTER TABLE authz_policies FORCE ROW LEVEL SECURITY;

CREATE POLICY tenant_isolation ON authz_policies
    TO ezcbt_app
    USING      (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid)
    WITH CHECK (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid);

-- Log keputusan (PRD 3.6, Q-063): setiap deny dan setiap allow atas izin sensitif/terkunci.
-- policy_ids = @id kebijakan penentu (kosong bila ditolak karena RBAC tidak memberi izin);
-- mode = mode PolicySet yang menghasilkan keputusan. Append-only.
CREATE TABLE authz_decision_logs (
    tenant_id        uuid NOT NULL REFERENCES tenants (id),
    id               uuid NOT NULL,
    created_at       timestamptz NOT NULL DEFAULT now(),
    user_id          uuid NOT NULL,
    session_id       uuid NOT NULL,
    active_role_ids  uuid[] NOT NULL,
    action           text NOT NULL,
    resource_type    text NOT NULL,
    resource_id      text,
    decision         text NOT NULL CHECK (decision IN ('allow', 'deny')),
    rbac_granted     boolean NOT NULL,
    policy_ids       text[] NOT NULL,
    mode             text NOT NULL CHECK (mode IN ('enforce', 'shadow')),
    PRIMARY KEY (tenant_id, created_at, id)
) PARTITION BY RANGE (created_at);
CREATE INDEX authz_decision_logs_user_idx
    ON authz_decision_logs (tenant_id, user_id, created_at DESC);

ALTER TABLE authz_decision_logs ENABLE ROW LEVEL SECURITY;
ALTER TABLE authz_decision_logs FORCE ROW LEVEL SECURITY;

CREATE POLICY tenant_isolation ON authz_decision_logs
    TO ezcbt_app
    USING      (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid)
    WITH CHECK (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid);

-- Divergensi mode shadow (PRD 3.8, Q-063): keputusan enforce berbeda dari enforce + shadow.
-- policy_ids = @id penentu keputusan shadow. Append-only.
CREATE TABLE authz_divergences (
    tenant_id         uuid NOT NULL REFERENCES tenants (id),
    id                uuid NOT NULL,
    created_at        timestamptz NOT NULL DEFAULT now(),
    user_id           uuid NOT NULL,
    session_id        uuid NOT NULL,
    action            text NOT NULL,
    resource_type     text NOT NULL,
    resource_id       text,
    enforce_decision  text NOT NULL CHECK (enforce_decision IN ('allow', 'deny')),
    shadow_decision   text NOT NULL CHECK (shadow_decision IN ('allow', 'deny')),
    policy_ids        text[] NOT NULL,
    PRIMARY KEY (tenant_id, created_at, id),
    CHECK (enforce_decision <> shadow_decision)
) PARTITION BY RANGE (created_at);

ALTER TABLE authz_divergences ENABLE ROW LEVEL SECURITY;
ALTER TABLE authz_divergences FORCE ROW LEVEL SECURITY;

CREATE POLICY tenant_isolation ON authz_divergences
    TO ezcbt_app
    USING      (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid)
    WITH CHECK (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid);

-- Partisi awal: bulan berjalan + 3 bulan (BE §10.4).
SELECT ensure_monthly_partitions(3);

-- Kenaikan authz_epoch (BE §9.8, Q-064). ezcbt_app hanya punya SELECT pada tenants (BE §5.1) dan
-- tenants tidak ber-RLS; fungsi ini (milik ezcbt_owner) hanya menaikkan epoch tenant dari
-- konteks transaksi berjalan (app.tenant_id, diisi TenantTx) dan mengembalikan nilai barunya.
CREATE FUNCTION bump_authz_epoch()
RETURNS bigint
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = pg_catalog, pg_temp
AS $$
DECLARE
    tenant  uuid := NULLIF(current_setting('app.tenant_id', true), '')::uuid;
    epoch   bigint;
BEGIN
    IF tenant IS NULL THEN
        RAISE EXCEPTION 'bump_authz_epoch membutuhkan app.tenant_id';
    END IF;
    UPDATE public.tenants SET authz_epoch = authz_epoch + 1
     WHERE id = tenant
    RETURNING authz_epoch INTO epoch;
    IF epoch IS NULL THEN
        RAISE EXCEPTION 'tenant % tidak ada', tenant;
    END IF;
    RETURN epoch;
END;
$$;

-- Job assignment_expiry (BE §12, Q-047): tiap 5 menit, satu jadwal platform untuk semua tenant.
INSERT INTO job_schedules (kind, tenant_id, cron, next_run_at, enabled)
VALUES ('assignment_expiry', NULL, '*/5 * * * *', now(), true);

-- Hak akses (BE §5.1, Q-063, Q-069).
GRANT SELECT, INSERT ON authz_policies TO ezcbt_app;
GRANT UPDATE (mode, params, version) ON authz_policies TO ezcbt_app;
GRANT SELECT, INSERT ON authz_decision_logs, authz_divergences TO ezcbt_app;
REVOKE ALL ON FUNCTION bump_authz_epoch() FROM PUBLIC;
GRANT EXECUTE ON FUNCTION bump_authz_epoch() TO ezcbt_app;
