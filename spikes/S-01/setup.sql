-- S-01: tabel uji dengan templat RLS BE §5.3 persis, 2 tenant sintetis. Dijalankan superuser
-- setelah crates/migrator/sql/bootstrap.sql. Aman diulang.
SET ROLE ezcbt_owner;

CREATE TABLE IF NOT EXISTS spike_rows (
    tenant_id  uuid NOT NULL,
    id         uuid NOT NULL,
    payload    text NOT NULL,
    PRIMARY KEY (tenant_id, id)
);

ALTER TABLE spike_rows ENABLE ROW LEVEL SECURITY;
ALTER TABLE spike_rows FORCE ROW LEVEL SECURITY;

DROP POLICY IF EXISTS tenant_isolation ON spike_rows;
CREATE POLICY tenant_isolation ON spike_rows
    TO ezcbt_app
    USING      (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid)
    WITH CHECK (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid);

GRANT SELECT, INSERT ON spike_rows TO ezcbt_app;

-- FORCE RLS juga berlaku bagi pemilik tabel; seed diisi superuser (melewati RLS).
RESET ROLE;
TRUNCATE spike_rows;
INSERT INTO spike_rows (tenant_id, id, payload)
SELECT t.tenant_id, gen_random_uuid(), 'baris-' || g
FROM (VALUES ('0193a000-0000-7000-8000-00000000a001'::uuid),
             ('0193a000-0000-7000-8000-00000000b001'::uuid)) AS t(tenant_id),
     generate_series(1, 100) AS g;
