-- Katalog izin, peran, hierarki, dan penugasan (PRD 3.2, 3.3; BE §9.1–9.3). Kolom dikunci lewat
-- persetujuan rencana F0-12. Peran sistem di-seed per tenant oleh use case SeedSystemRoles lewat
-- ezcbt_app (Q-057), bukan oleh migrasi ini.

-- Katalog izin global (tabel platform, BE §9.1). Isinya disinkronkan ezcbt-migrator dari
-- crates/domain/src/authz/catalog.rs setelah migrasi.
CREATE TABLE permissions (
    key          text PRIMARY KEY CHECK (key ~ '^[a-z][a-z0-9_]*:[a-z][a-z0-9_]*$'),
    sensitivity  text NOT NULL CHECK (sensitivity IN ('normal', 'sensitive', 'locked')),
    -- Cakupan penugasan yang sah untuk izin ini.
    scopes       text[] NOT NULL CHECK (cardinality(scopes) > 0 AND scopes <@ ARRAY[
                     'tenant', 'exam', 'exam_session', 'exam_room', 'class', 'subject']::text[])
);

-- Peran tenant (BE §9.2). Peran sistem memakai kode PRD 3.2 (sama dengan users.role).
-- is_locked: peran memuat izin terkunci (langsung atau lewat junior) sehingga tidak dapat
-- diwarisi peran kustom (Q-055); hanya peran sistem.
CREATE TABLE roles (
    tenant_id  uuid NOT NULL REFERENCES tenants (id),
    id         uuid NOT NULL,
    key        text NOT NULL CHECK (key ~ '^[a-z][a-z0-9_]*$'),
    name       text NOT NULL CHECK (name <> ''),
    is_system  boolean NOT NULL DEFAULT false,
    is_locked  boolean NOT NULL DEFAULT false,
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT roles_key_key UNIQUE (tenant_id, key),
    CHECK (is_system OR NOT is_locked)
);

-- Sisi hierarki: senior mewarisi izin junior. Siklus ditolak use case (BE §9.2).
CREATE TABLE role_hierarchy (
    tenant_id  uuid NOT NULL REFERENCES tenants (id),
    senior_id  uuid NOT NULL,
    junior_id  uuid NOT NULL,
    PRIMARY KEY (tenant_id, senior_id, junior_id),
    FOREIGN KEY (tenant_id, senior_id) REFERENCES roles (tenant_id, id),
    FOREIGN KEY (tenant_id, junior_id) REFERENCES roles (tenant_id, id),
    CHECK (senior_id <> junior_id)
);
CREATE INDEX role_hierarchy_junior_idx ON role_hierarchy (tenant_id, junior_id);

-- Penutupan transitif role_hierarchy, termasuk baris diri sendiri (depth 0); depth = panjang jalur
-- terpendek. Dipelihara dalam transaksi yang sama dengan perubahan role_hierarchy (BE §9.2).
CREATE TABLE role_closure (
    tenant_id      uuid NOT NULL REFERENCES tenants (id),
    ancestor_id    uuid NOT NULL,
    descendant_id  uuid NOT NULL,
    depth          integer NOT NULL CHECK (depth >= 0),
    PRIMARY KEY (tenant_id, ancestor_id, descendant_id),
    FOREIGN KEY (tenant_id, ancestor_id) REFERENCES roles (tenant_id, id),
    FOREIGN KEY (tenant_id, descendant_id) REFERENCES roles (tenant_id, id),
    CHECK ((depth = 0) = (ancestor_id = descendant_id))
);
CREATE INDEX role_closure_descendant_idx ON role_closure (tenant_id, descendant_id);

-- Izin langsung sebuah peran. FK ke permissions tanpa cascade: izin yang masih dipakai tidak dapat
-- dihapus dari katalog tanpa migrasi pembersih (BE §9.1).
CREATE TABLE role_permissions (
    tenant_id       uuid NOT NULL REFERENCES tenants (id),
    role_id         uuid NOT NULL,
    permission_key  text NOT NULL REFERENCES permissions (key),
    PRIMARY KEY (tenant_id, role_id, permission_key),
    FOREIGN KEY (tenant_id, role_id) REFERENCES roles (tenant_id, id)
);

-- Penugasan peran bercakupan dan bermasa berlaku (BE §9.3). Kolom referensi yang tidak relevan
-- untuk scope_type bernilai NULL. FK ke ujian, sesi, ruang, kelas, dan mapel ditambahkan tugas
-- yang membuat tabelnya. granted_by NULL = sistem (Q-056).
CREATE TABLE user_role_assignments (
    tenant_id        uuid NOT NULL REFERENCES tenants (id),
    id               uuid NOT NULL,
    user_id          uuid NOT NULL,
    role_id          uuid NOT NULL,
    scope_type       text NOT NULL CHECK (scope_type IN ('tenant', 'exam', 'exam_session',
                                                         'exam_room', 'class', 'subject')),
    exam_id          uuid,
    session_slot_id  uuid,
    room_id          uuid,
    class_id         uuid,
    subject_id       uuid,
    valid_from       timestamptz NOT NULL DEFAULT now(),
    valid_until      timestamptz,
    granted_by       uuid,
    created_at       timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (tenant_id, id),
    FOREIGN KEY (tenant_id, user_id) REFERENCES users (tenant_id, id),
    FOREIGN KEY (tenant_id, role_id) REFERENCES roles (tenant_id, id),
    FOREIGN KEY (tenant_id, granted_by) REFERENCES users (tenant_id, id),
    CONSTRAINT user_role_assignments_scope_check CHECK (
        (exam_id IS NOT NULL) = (scope_type IN ('exam', 'exam_session', 'exam_room'))
        AND (session_slot_id IS NOT NULL) = (scope_type = 'exam_session')
        AND (room_id IS NOT NULL) = (scope_type = 'exam_room')
        AND (class_id IS NOT NULL) = (scope_type = 'class')
        AND (subject_id IS NOT NULL) = (scope_type = 'subject')
    ),
    CHECK (valid_until IS NULL OR valid_until > valid_from)
);
CREATE INDEX user_role_assignments_user_idx ON user_role_assignments (tenant_id, user_id);
CREATE INDEX user_role_assignments_role_idx ON user_role_assignments (tenant_id, role_id);

-- Templat RLS BE §5.3 untuk kelima tabel tenant.
ALTER TABLE roles ENABLE ROW LEVEL SECURITY;
ALTER TABLE roles FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation ON roles
    TO ezcbt_app
    USING      (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid)
    WITH CHECK (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid);

ALTER TABLE role_hierarchy ENABLE ROW LEVEL SECURITY;
ALTER TABLE role_hierarchy FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation ON role_hierarchy
    TO ezcbt_app
    USING      (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid)
    WITH CHECK (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid);

ALTER TABLE role_closure ENABLE ROW LEVEL SECURITY;
ALTER TABLE role_closure FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation ON role_closure
    TO ezcbt_app
    USING      (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid)
    WITH CHECK (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid);

ALTER TABLE role_permissions ENABLE ROW LEVEL SECURITY;
ALTER TABLE role_permissions FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation ON role_permissions
    TO ezcbt_app
    USING      (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid)
    WITH CHECK (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid);

ALTER TABLE user_role_assignments ENABLE ROW LEVEL SECURITY;
ALTER TABLE user_role_assignments FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation ON user_role_assignments
    TO ezcbt_app
    USING      (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid)
    WITH CHECK (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid);

-- Hak akses (BE §5.1, Q-019). Hanya yang dipakai F0-12: seed dan penambahan sisi hierarki.
-- UPDATE role_closure untuk memperpendek depth saat jalur baru lebih pendek. Pengubahan dan
-- pencabutan ditambahkan bersama API Kontrol Akses (F0-28).
GRANT SELECT ON permissions TO ezcbt_app;
GRANT SELECT, INSERT ON roles, role_hierarchy, role_permissions, user_role_assignments TO ezcbt_app;
GRANT SELECT, INSERT, UPDATE ON role_closure TO ezcbt_app;
