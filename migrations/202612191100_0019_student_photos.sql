-- F1-02.3: foto siswa dari ZIP massal (PRD MST-03, 8; BE §12, §14; Q-121).
--
-- Foto disimpan sebagai `media_assets` kategori `photos` (objek di
-- `tenants/{tenant_id}/photos/{id}.{ext}`, nama acak) dan dirujuk `students.photo_asset_id`. Foto
-- lama di-soft-delete saat diganti; objek dan barisnya dihapus permanen oleh job retensi.

ALTER TABLE media_assets
    ADD COLUMN category text NOT NULL DEFAULT 'media'
        CONSTRAINT media_assets_category_check CHECK (category IN ('media', 'photos'));

ALTER TABLE media_assets DROP CONSTRAINT media_assets_storage_key_check;
ALTER TABLE media_assets ADD CONSTRAINT media_assets_storage_key_check
    CHECK (storage_key = 'tenants/' || tenant_id || '/' || category || '/' || id || '.' || ext);

-- Foto siswa selalu gambar.
ALTER TABLE media_assets ADD CONSTRAINT media_assets_photo_kind_check
    CHECK (category <> 'photos' OR kind = 'image');

-- Soft delete foto yang diganti (BE §10.5).
GRANT UPDATE (deleted_at) ON media_assets TO ezcbt_app;

ALTER TABLE students
    ADD COLUMN photo_asset_id uuid,
    ADD CONSTRAINT students_photo_asset_fkey FOREIGN KEY (tenant_id, photo_asset_id)
        REFERENCES media_assets (tenant_id, id);

-- Job yang boleh dibuat tenant: `import_photos_zip` (Q-121) juga tidak diulang otomatis, karena foto
-- yang sudah terpasang akan terhitung ulang.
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
    END;
    IF attempts IS NULL THEN
        RAISE EXCEPTION 'jenis job % tidak boleh dibuat tenant', job_kind;
    END IF;
    INSERT INTO public.jobs (id, tenant_id, kind, payload, run_at, max_attempts)
    VALUES (job_id, tenant, job_kind, job_payload, now(), attempts);
END;
$$;
