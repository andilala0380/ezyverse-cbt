-- Sesi ujian dan ruang ujian sebagai entitas master (PRD MST-06, 8; Q-113 opsi a). Nama unik per
-- tenant tanpa membedakan huruf besar/kecil di antara yang belum dihapus: indeks unik parsial
-- `*_name_key` menjadi pagar bila dua pembuatan berjalan bersamaan. `capacity` opsional dan di
-- F1-01.4 hanya disimpan. Sesi di master tanpa jam; jam ada di jadwal tiap ujian (EXM-06).

-- Urutan alami: angka di dalam nama dibandingkan sebagai bilangan ("Sesi 2" sebelum "Sesi 10").
CREATE COLLATION natural_sort (provider = icu, locale = 'und-u-kn-true');

CREATE TABLE exam_session_slots (
    tenant_id   uuid        NOT NULL REFERENCES tenants (id),
    id          uuid        NOT NULL,
    name        text        NOT NULL CONSTRAINT exam_session_slots_name_check
                                CHECK (name = btrim(name) AND char_length(name) BETWEEN 1 AND 64),
    capacity    integer     CONSTRAINT exam_session_slots_capacity_check
                                CHECK (capacity BETWEEN 1 AND 9999),
    created_at  timestamptz NOT NULL DEFAULT now(),
    updated_at  timestamptz NOT NULL DEFAULT now(),
    deleted_at  timestamptz,
    PRIMARY KEY (tenant_id, id)
);

CREATE UNIQUE INDEX exam_session_slots_name_key
    ON exam_session_slots (tenant_id, lower(name)) WHERE deleted_at IS NULL;

CREATE TABLE rooms (
    tenant_id   uuid        NOT NULL REFERENCES tenants (id),
    id          uuid        NOT NULL,
    name        text        NOT NULL CONSTRAINT rooms_name_check
                                CHECK (name = btrim(name) AND char_length(name) BETWEEN 1 AND 64),
    capacity    integer     CONSTRAINT rooms_capacity_check CHECK (capacity BETWEEN 1 AND 9999),
    created_at  timestamptz NOT NULL DEFAULT now(),
    updated_at  timestamptz NOT NULL DEFAULT now(),
    deleted_at  timestamptz,
    PRIMARY KEY (tenant_id, id)
);

CREATE UNIQUE INDEX rooms_name_key ON rooms (tenant_id, lower(name)) WHERE deleted_at IS NULL;

ALTER TABLE exam_session_slots ENABLE ROW LEVEL SECURITY;
ALTER TABLE exam_session_slots FORCE ROW LEVEL SECURITY;
ALTER TABLE rooms ENABLE ROW LEVEL SECURITY;
ALTER TABLE rooms FORCE ROW LEVEL SECURITY;

CREATE POLICY tenant_isolation ON exam_session_slots
    TO ezcbt_app
    USING      (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid)
    WITH CHECK (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid);

CREATE POLICY tenant_isolation ON rooms
    TO ezcbt_app
    USING      (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid)
    WITH CHECK (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid);

-- Hapus hanya soft delete (BE §10.5); penghapusan permanen oleh job retensi atau pengakhiran tenant.
GRANT SELECT, INSERT, UPDATE ON exam_session_slots, rooms TO ezcbt_app;
