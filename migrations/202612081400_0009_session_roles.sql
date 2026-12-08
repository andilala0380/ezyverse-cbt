-- Aktivasi peran dalam sesi (BE §9.4; PRD 3.3, 3.4; Q-071 s.d. Q-075).

-- Pilihan peran per sesi (Q-074). Baris hanya ada setelah pengguna memilih lewat
-- PUT /auth/session/roles: active = true dipilih, false dinonaktifkan. Peran yang berlaku tanpa
-- baris (baru ditugaskan, atau belum pernah dipilih) aktif bila tidak melanggar DSD.
CREATE TABLE session_active_roles (
    tenant_id   uuid NOT NULL,
    session_id  uuid NOT NULL,
    role_id     uuid NOT NULL,
    active      boolean NOT NULL,
    PRIMARY KEY (tenant_id, session_id, role_id),
    FOREIGN KEY (tenant_id, session_id) REFERENCES sessions (tenant_id, id) ON DELETE CASCADE,
    FOREIGN KEY (tenant_id, role_id) REFERENCES roles (tenant_id, id) ON DELETE CASCADE
);

ALTER TABLE session_active_roles ENABLE ROW LEVEL SECURITY;
ALTER TABLE session_active_roles FORCE ROW LEVEL SECURITY;

CREATE POLICY tenant_isolation ON session_active_roles
    TO ezcbt_app
    USING      (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid)
    WITH CHECK (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid);

-- Epoch izin per sesi (Q-073): dinaikkan setiap pilihan peran berubah. Cache izin sesi dipakai
-- hanya bila epoch tenant dan epoch sesi sama dengan nilai di sini.
ALTER TABLE sessions ADD COLUMN authz_epoch bigint NOT NULL DEFAULT 0;

GRANT SELECT, INSERT, UPDATE, DELETE ON session_active_roles TO ezcbt_app;
