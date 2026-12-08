-- Audit log tenant dan platform, riwayat login (PRD AUD-02, AUD-03, 8; BE §5.5, §10.4).
-- Kolom dikunci lewat persetujuan rencana F0-22 (Q-051). Kode aksi berformat `sumber:aksi` (Q-052).
-- Ketiga tabel append-only: tidak ada hak UPDATE atau DELETE untuk role aplikasi. Penghapusan data
-- lama hanya lewat retensi partisi (AUD-04).

-- Audit log tenant (AUD-02). Tabel tenant dengan templat RLS BE §5.3, dipartisi per bulan
-- (BE §10.4); partisi dibuat job partition_maintenance.
CREATE TABLE audit_logs (
    tenant_id                 uuid NOT NULL REFERENCES tenants (id),
    id                        uuid NOT NULL,
    created_at                timestamptz NOT NULL DEFAULT now(),
    -- Pelaku: pengguna sekolah, pengguna platform (impersonasi, F0-18), atau sistem (job).
    actor_kind                text NOT NULL CHECK (actor_kind IN ('user', 'platform_user', 'system')),
    actor_id                  uuid,
    -- Sesi impersonasi tempat aksi terjadi; FK ke impersonation_sessions ditambahkan F0-18.
    impersonation_session_id  uuid,
    action                    text NOT NULL CHECK (action ~ '^[a-z][a-z0-9_]*:[a-z][a-z0-9_]*$'),
    resource_type             text,
    resource_id               text,
    details                   jsonb NOT NULL DEFAULT '{}' CHECK (jsonb_typeof(details) = 'object'),
    ip                        inet,
    PRIMARY KEY (tenant_id, created_at, id),
    CHECK ((actor_kind = 'system') = (actor_id IS NULL))
) PARTITION BY RANGE (created_at);

ALTER TABLE audit_logs ENABLE ROW LEVEL SECURITY;
ALTER TABLE audit_logs FORCE ROW LEVEL SECURITY;

CREATE POLICY tenant_isolation ON audit_logs
    TO ezcbt_app
    USING      (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid)
    WITH CHECK (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid);

-- Riwayat login per pengguna (AUD-03, BE §8.1 langkah 7). Login berhasil dan gagal untuk akun
-- yang ada (Q-054); username yang tidak dikenal tidak dicatat. outcome = success atau kode galat
-- BE §7.2 yang dikembalikan.
CREATE TABLE login_logs (
    tenant_id     uuid NOT NULL REFERENCES tenants (id),
    id            uuid NOT NULL,
    created_at    timestamptz NOT NULL DEFAULT now(),
    user_id       uuid NOT NULL,
    -- Terisi untuk login berhasil.
    session_id    uuid,
    outcome       text NOT NULL CHECK (outcome IN ('success', 'invalid_credentials',
                                                   'account_blocked_violation', 'account_in_use',
                                                   'device_approval_pending')),
    -- Entri paling kanan X-Forwarded-For, atau alamat soket (Q-053).
    ip            inet,
    user_agent    text CHECK (char_length(user_agent) <= 512),
    device_id     text,
    device_label  text,
    PRIMARY KEY (tenant_id, created_at, id),
    FOREIGN KEY (tenant_id, user_id) REFERENCES users (tenant_id, id),
    CHECK ((outcome = 'success') = (session_id IS NOT NULL))
) PARTITION BY RANGE (created_at);
CREATE INDEX login_logs_user_idx ON login_logs (tenant_id, user_id, created_at DESC);

ALTER TABLE login_logs ENABLE ROW LEVEL SECURITY;
ALTER TABLE login_logs FORCE ROW LEVEL SECURITY;

CREATE POLICY tenant_isolation ON login_logs
    TO ezcbt_app
    USING      (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid)
    WITH CHECK (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid);

-- Audit log platform (PRD 8, PLT-04; Q-021). Tabel platform tanpa RLS (BE §5.5) dan tanpa partisi
-- (BE §10.4). FK pelaku ke platform_users ditambahkan F0-18.
CREATE TABLE platform_audit_logs (
    id                        uuid PRIMARY KEY,
    created_at                timestamptz NOT NULL DEFAULT now(),
    actor_platform_user_id    uuid,
    tenant_id                 uuid REFERENCES tenants (id),
    impersonation_session_id  uuid,
    action                    text NOT NULL CHECK (action ~ '^[a-z][a-z0-9_]*:[a-z][a-z0-9_]*$'),
    resource_type             text,
    resource_id               text,
    details                   jsonb NOT NULL DEFAULT '{}' CHECK (jsonb_typeof(details) = 'object'),
    ip                        inet
);
CREATE INDEX platform_audit_logs_created_at_idx ON platform_audit_logs (created_at);

-- Partisi awal: bulan berjalan + 3 bulan (BE §10.4), agar penulisan tidak menunggu job pertama.
SELECT ensure_monthly_partitions(3);

-- Hak akses (BE §5.1, Q-019). Partisi dimiliki ezcbt_owner tanpa hak untuk role aplikasi, sehingga
-- hanya dapat diakses lewat tabel induk yang ber-RLS.
GRANT SELECT, INSERT ON audit_logs, login_logs TO ezcbt_app;
GRANT SELECT, INSERT ON platform_audit_logs TO ezcbt_platform;
