-- F1-06.1: import soal massal (PRD QB-08, QB-09, 6.4; BE §12; Q-136 opsi a).
--
-- Body import (JSON) disimpan di `tenants/{tenant_id}/imports/{id}.json`, lalu job
-- `import_questions` memvalidasi ulang dan menyimpan semua soal dalam satu transaksi dengan baris
-- paket dikunci `FOR UPDATE`. Tidak ada tabel baru: hasil di `job_runs` (Q-118).

-- Job yang boleh dibuat tenant: `import_questions` juga tidak diulang otomatis, agar soal tidak
-- tersimpan dua kali.
CREATE OR REPLACE FUNCTION enqueue_tenant_job(job_id uuid, job_kind text, job_payload jsonb)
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
    attempts := CASE job_kind
        WHEN 'import_students' THEN 1
        WHEN 'import_photos_zip' THEN 1
        WHEN 'import_questions' THEN 1
    END;
    IF attempts IS NULL THEN
        RAISE EXCEPTION 'jenis job % tidak boleh dibuat tenant', job_kind;
    END IF;
    INSERT INTO public.jobs (id, tenant_id, kind, payload, run_at, max_attempts)
    VALUES (job_id, tenant, job_kind, job_payload, now(), attempts);
END;
$$;
