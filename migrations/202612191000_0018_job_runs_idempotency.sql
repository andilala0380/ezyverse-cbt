-- F1-02.2: kunci idempoten, progres job on-demand tenant, dan pembuatan job oleh ezcbt_app
-- (PRD 8, 9; BE §12; Q-115, Q-118, Q-119).

-- Kunci Idempotency-Key (Q-115). Disimpan 24 jam: baris yang lebih tua diabaikan dan ditimpa
-- saat kunci yang sama dipakai lagi.
CREATE TABLE idempotency_keys (
    tenant_id     uuid        NOT NULL REFERENCES tenants (id),
    key           uuid        NOT NULL,
    user_id       uuid        NOT NULL,
    route         text        NOT NULL CONSTRAINT idempotency_keys_route_check CHECK (btrim(route) <> ''),
    -- SHA-256 atas rute dan isi request (ADR-0011).
    request_hash  bytea       NOT NULL CONSTRAINT idempotency_keys_request_hash_check
                                  CHECK (octet_length(request_hash) = 32),
    response      jsonb       NOT NULL,
    created_at    timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (tenant_id, key),
    CONSTRAINT idempotency_keys_user_fkey FOREIGN KEY (tenant_id, user_id)
        REFERENCES users (tenant_id, id)
);

ALTER TABLE idempotency_keys ENABLE ROW LEVEL SECURITY;
ALTER TABLE idempotency_keys FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation ON idempotency_keys
    TO ezcbt_app
    USING      (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid)
    WITH CHECK (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid);

GRANT SELECT, INSERT, DELETE ON idempotency_keys TO ezcbt_app;

-- Progres dan hasil job on-demand tenant (Q-118). id = jobs.id; tanpa kunci asing ke jobs agar
-- retensi jobs tidak terikat tabel tenant. Dibuat API, diperbarui worker lewat TenantTx.
CREATE TABLE job_runs (
    tenant_id   uuid        NOT NULL REFERENCES tenants (id),
    id          uuid        NOT NULL,
    kind        text        NOT NULL CONSTRAINT job_runs_kind_check CHECK (kind ~ '^[a-z][a-z0-9_]*$'),
    created_by  uuid        NOT NULL,
    status      text        NOT NULL DEFAULT 'queued' CONSTRAINT job_runs_status_check
                                CHECK (status IN ('queued', 'running', 'succeeded', 'failed')),
    total       integer     NOT NULL CONSTRAINT job_runs_total_check CHECK (total >= 0),
    processed   integer     NOT NULL DEFAULT 0 CONSTRAINT job_runs_processed_check CHECK (processed >= 0),
    created     integer     NOT NULL DEFAULT 0 CONSTRAINT job_runs_created_check CHECK (created >= 0),
    updated     integer     NOT NULL DEFAULT 0 CONSTRAINT job_runs_updated_check CHECK (updated >= 0),
    failed      integer     NOT NULL DEFAULT 0 CONSTRAINT job_runs_failed_check CHECK (failed >= 0),
    -- [{row, field, code, constraint?}], paling banyak 5.000 entri (Q-118).
    errors      jsonb       NOT NULL DEFAULT '[]' CONSTRAINT job_runs_errors_check
                                CHECK (jsonb_typeof(errors) = 'array'
                                       AND jsonb_array_length(errors) <= 5000),
    created_at  timestamptz NOT NULL DEFAULT now(),
    updated_at  timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT job_runs_created_by_fkey FOREIGN KEY (tenant_id, created_by)
        REFERENCES users (tenant_id, id)
);

ALTER TABLE job_runs ENABLE ROW LEVEL SECURITY;
ALTER TABLE job_runs FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation ON job_runs
    TO ezcbt_app
    USING      (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid)
    WITH CHECK (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid);

GRANT SELECT, INSERT, UPDATE ON job_runs TO ezcbt_app;

-- Pembuatan job on-demand oleh ezcbt_app tanpa hak langsung atas jobs (Q-118): dijalankan sebagai
-- pemilik fungsi (ezcbt_owner). tenant_id diambil dari konteks transaksi (TenantTx, BE §5.4), bukan
-- dari argumen; hanya jenis job di daftar ini yang boleh dibuat, masing-masing dengan max_attempts-nya.
CREATE FUNCTION enqueue_tenant_job(job_id uuid, job_kind text, job_payload jsonb)
RETURNS void
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = pg_catalog, pg_temp
AS $$
DECLARE
    tenant    uuid := NULLIF(current_setting('app.tenant_id', true), '')::uuid;
    attempts  integer;
BEGIN
    IF tenant IS NULL THEN
        RAISE EXCEPTION 'enqueue_tenant_job tanpa app.tenant_id';
    END IF;
    -- import_students tidak diulang otomatis: baris yang sudah tersimpan akan terhitung ulang.
    attempts := CASE job_kind WHEN 'import_students' THEN 1 END;
    IF attempts IS NULL THEN
        RAISE EXCEPTION 'jenis job % tidak boleh dibuat tenant', job_kind;
    END IF;
    INSERT INTO public.jobs (id, tenant_id, kind, payload, run_at, max_attempts)
    VALUES (job_id, tenant, job_kind, job_payload, now(), attempts);
END;
$$;

REVOKE ALL ON FUNCTION enqueue_tenant_job(uuid, text, jsonb) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION enqueue_tenant_job(uuid, text, jsonb) TO ezcbt_app;
