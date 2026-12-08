-- Batasan RBAC (PRD 3.4; BE §9.5; Q-059..Q-062). Kolom mengikuti BE §9.5. Batasan sistem di-seed
-- per tenant oleh use case SeedSystemRoles lewat ezcbt_app, bersama peran sistem (Q-057).

-- Separation of duty. SSD dicek saat penugasan, DSD saat aktivasi peran (F0-16): ditolak bila
-- jumlah peran pengguna dalam role_ids melebihi max_count. Elemen role_ids tidak ber-FK;
-- integritasnya dijaga use case. SSD sistem Siswa ↔ staf: satu baris {siswa, peran staf} per
-- peran staf dengan max_count 1 (Q-060).
CREATE TABLE sod_constraints (
    tenant_id  uuid NOT NULL REFERENCES tenants (id),
    id         uuid NOT NULL,
    kind       text NOT NULL CHECK (kind IN ('ssd', 'dsd')),
    role_ids   uuid[] NOT NULL CHECK (cardinality(role_ids) >= 2),
    max_count  integer NOT NULL,
    enabled    boolean NOT NULL DEFAULT true,
    is_system  boolean NOT NULL DEFAULT false,
    PRIMARY KEY (tenant_id, id),
    CHECK (max_count >= 1 AND max_count < cardinality(role_ids))
);

-- Kardinalitas per peran. Jumlah aktif = pengguna berbeda berstatus active dengan penugasan
-- bercakupan tenant yang berlaku sekarang; min_active hanya menghitung penugasan tanpa
-- valid_until (Q-062). max_active NULL = tanpa batas atas.
CREATE TABLE role_cardinality (
    tenant_id   uuid NOT NULL REFERENCES tenants (id),
    role_id     uuid NOT NULL,
    min_active  integer NOT NULL DEFAULT 0 CHECK (min_active >= 0),
    max_active  integer,
    PRIMARY KEY (tenant_id, role_id),
    FOREIGN KEY (tenant_id, role_id) REFERENCES roles (tenant_id, id),
    CHECK (max_active IS NULL OR max_active >= greatest(min_active, 1))
);

-- Templat RLS BE §5.3.
ALTER TABLE sod_constraints ENABLE ROW LEVEL SECURITY;
ALTER TABLE sod_constraints FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation ON sod_constraints
    TO ezcbt_app
    USING      (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid)
    WITH CHECK (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid);

ALTER TABLE role_cardinality ENABLE ROW LEVEL SECURITY;
ALTER TABLE role_cardinality FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation ON role_cardinality
    TO ezcbt_app
    USING      (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid)
    WITH CHECK (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid);

-- Hak akses (BE §5.1, Q-019). Hanya yang dipakai F0-13: seed, penugasan, pencabutan (DELETE;
-- riwayatnya di audit_logs), dan pengaturan batas atas.
GRANT SELECT, INSERT ON sod_constraints TO ezcbt_app;
GRANT SELECT, INSERT ON role_cardinality TO ezcbt_app;
GRANT UPDATE (max_active) ON role_cardinality TO ezcbt_app;
GRANT DELETE ON user_role_assignments TO ezcbt_app;
