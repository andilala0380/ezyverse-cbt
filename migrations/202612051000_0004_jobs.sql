-- F0-20: antrean job dan jadwal berulang (BE §12), pemeliharaan partisi (BE §10.4).
-- Tabel platform (BE §5.5): tanpa RLS, hanya role ezcbt_worker (BE §5.1). Status dan angka
-- antrean dari Q-048; format jadwal dari Q-049; pembuatan partisi dari Q-045.

-- Antrean job. tenant_id NULL = job platform (misalnya partition_maintenance).
CREATE TABLE jobs (
    id            uuid PRIMARY KEY,
    tenant_id     uuid REFERENCES tenants (id),
    kind          text NOT NULL CHECK (kind ~ '^[a-z][a-z0-9_]*$'),
    payload       jsonb NOT NULL DEFAULT '{}' CHECK (jsonb_typeof(payload) = 'object'),
    -- Penjadwal dan pemanggil on-demand mencegah job ganda lewat kunci ini (BE §12).
    dedupe_key    text CONSTRAINT jobs_dedupe_key_key UNIQUE,
    run_at        timestamptz NOT NULL,
    status        text NOT NULL DEFAULT 'queued'
                       CHECK (status IN ('queued', 'running', 'succeeded', 'failed')),
    attempts      integer NOT NULL DEFAULT 0 CHECK (attempts >= 0),
    max_attempts  integer NOT NULL DEFAULT 5 CHECK (max_attempts >= 1),
    locked_by     text,
    locked_until  timestamptz,
    last_error    text,
    created_at    timestamptz NOT NULL DEFAULT now(),
    -- Lease hanya ada selama job berjalan.
    CHECK ((status = 'running') = (locked_by IS NOT NULL AND locked_until IS NOT NULL))
);
-- Pengambilan job: status = 'queued' AND run_at <= now() ORDER BY run_at.
CREATE INDEX jobs_queued_run_at_idx ON jobs (run_at) WHERE status = 'queued';
-- Pengembalian lease yang habis karena worker mati.
CREATE INDEX jobs_running_locked_until_idx ON jobs (locked_until) WHERE status = 'running';

-- Jadwal berulang: cron 5 kolom dihitung dalam UTC (Q-049). Satu baris per (kind, tenant).
CREATE TABLE job_schedules (
    kind         text NOT NULL CHECK (kind ~ '^[a-z][a-z0-9_]*$'),
    tenant_id    uuid REFERENCES tenants (id),
    cron         text NOT NULL CHECK (btrim(cron) <> ''),
    next_run_at  timestamptz NOT NULL,
    enabled      boolean NOT NULL DEFAULT true,
    CONSTRAINT job_schedules_kind_tenant_key UNIQUE NULLS NOT DISTINCT (kind, tenant_id)
);

-- Partisi bulanan (BE §10.4, Q-045): DDL dijalankan sebagai pemilik fungsi (ezcbt_owner), sehingga
-- ezcbt_worker tidak butuh hak DDL. Semua tabel RANGE (created_at) di skema public ditemukan dari
-- katalog; partisi <induk>_pYYYYMM dibuat untuk bulan berjalan dan months_ahead bulan berikutnya,
-- dengan batas bulan dalam UTC. Partisi yang sudah ada dilewati. Mengembalikan jumlah partisi baru.
CREATE FUNCTION ensure_monthly_partitions(months_ahead integer)
RETURNS integer
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = pg_catalog, pg_temp
SET "TimeZone" = 'UTC'
AS $$
DECLARE
    parent       record;
    m            integer;
    month_start  timestamptz;
    part         text;
    created      integer := 0;
BEGIN
    IF months_ahead IS NULL OR months_ahead < 0 THEN
        RAISE EXCEPTION 'months_ahead harus >= 0';
    END IF;
    -- Dua worker yang berjalan bersamaan tidak saling bertabrakan membuat partisi yang sama.
    PERFORM pg_advisory_xact_lock(hashtext('ezcbt.ensure_monthly_partitions'));
    FOR parent IN
        SELECT c.relname
        FROM pg_partitioned_table p
        JOIN pg_class c ON c.oid = p.partrelid
        JOIN pg_namespace n ON n.oid = c.relnamespace
        JOIN pg_attribute a ON a.attrelid = c.oid AND a.attnum = p.partattrs[0]
        WHERE n.nspname = 'public'
          AND p.partstrat = 'r'
          AND p.partnatts = 1
          AND NOT c.relispartition
          AND a.attname = 'created_at'
        ORDER BY c.relname
    LOOP
        FOR m IN 0..months_ahead LOOP
            month_start := date_trunc('month', now()) + make_interval(months => m);
            part := parent.relname || '_p' || to_char(month_start, 'YYYYMM');
            -- PostgreSQL memotong nama > 63 byte diam-diam; tolak agar tidak membuat nama lain.
            IF octet_length(part) > 63 THEN
                RAISE EXCEPTION 'nama partisi % lebih dari 63 byte', part;
            END IF;
            IF to_regclass(format('public.%I', part)) IS NULL THEN
                EXECUTE format(
                    'CREATE TABLE public.%I PARTITION OF public.%I FOR VALUES FROM (%L) TO (%L)',
                    part, parent.relname, month_start, month_start + interval '1 month');
                created := created + 1;
            END IF;
        END LOOP;
    END LOOP;
    RETURN created;
END;
$$;

-- Jadwal global (Q-049): 18.00 UTC = 01.00 WIB. next_run_at = now() agar partisi terbentuk segera
-- setelah deploy.
INSERT INTO job_schedules (kind, tenant_id, cron, next_run_at, enabled)
VALUES ('partition_maintenance', NULL, '0 18 * * *', now(), true);

-- Hak akses (BE §5.1, Q-019): antrean hanya untuk ezcbt_worker.
GRANT SELECT, INSERT, UPDATE ON jobs, job_schedules TO ezcbt_worker;
REVOKE ALL ON FUNCTION ensure_monthly_partitions(integer) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION ensure_monthly_partitions(integer) TO ezcbt_worker;
