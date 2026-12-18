-- Siswa (PRD MST-01, AUTH-10, 8; BE §8.6; Q-114). Akun loginnya baris `users` peran `siswa`
-- (satu-satu lewat `user_id`); `students` menyimpan data sekolahnya.
--
-- `card_password_enc`: `version(1) ‖ nonce(12) ‖ ciphertext ‖ tag(16)`, AES-256-GCM dengan DEK
-- tenant dan AAD `tenant_id ‖ student_id ‖ "card_password"`, sehingga tidak dapat dipindah ke
-- baris atau tenant lain. Password teks biasa tidak pernah disimpan.
--
-- Hapus hanya soft delete; akun `users`-nya dinonaktifkan dan username tetap terpakai sampai
-- dibersihkan job retensi, agar riwayat tidak tersambung ke orang lain (Q-114). Kolom foto
-- ditambahkan F1-02.3.

-- Username unik per tenant tanpa membedakan huruf besar/kecil, untuk semua akun (Q-114). Indeks
-- lama `users_username_key` tetap ada; login tetap mencocokkan username persis.
CREATE UNIQUE INDEX users_username_ci_key ON users (tenant_id, lower(username));

CREATE TABLE students (
    tenant_id          uuid        NOT NULL REFERENCES tenants (id),
    id                 uuid        NOT NULL,
    user_id            uuid        NOT NULL,
    nisn               text        CONSTRAINT students_nisn_check CHECK (nisn ~ '^[0-9]{10}$'),
    name               text        NOT NULL CONSTRAINT students_name_check
                                       CHECK (name = btrim(name) AND char_length(name) BETWEEN 1 AND 100),
    -- Salah satu `tenant_settings.religions` saat ditulis; diperiksa use case.
    religion           text        CONSTRAINT students_religion_check
                                       CHECK (religion = btrim(religion) AND religion <> ''),
    class_id           uuid        NOT NULL,
    session_slot_id    uuid,
    room_id            uuid,
    card_password_enc  bytea       NOT NULL CONSTRAINT students_card_password_enc_check
                                       CHECK (octet_length(card_password_enc) > 29),
    created_at         timestamptz NOT NULL DEFAULT now(),
    updated_at         timestamptz NOT NULL DEFAULT now(),
    deleted_at         timestamptz,
    PRIMARY KEY (tenant_id, id),
    CONSTRAINT students_user_key UNIQUE (tenant_id, user_id),
    CONSTRAINT students_user_fkey FOREIGN KEY (tenant_id, user_id) REFERENCES users (tenant_id, id),
    CONSTRAINT students_class_fkey FOREIGN KEY (tenant_id, class_id)
        REFERENCES classes (tenant_id, id),
    CONSTRAINT students_session_slot_fkey FOREIGN KEY (tenant_id, session_slot_id)
        REFERENCES exam_session_slots (tenant_id, id),
    CONSTRAINT students_room_fkey FOREIGN KEY (tenant_id, room_id) REFERENCES rooms (tenant_id, id)
);

CREATE UNIQUE INDEX students_nisn_key ON students (tenant_id, nisn)
    WHERE deleted_at IS NULL AND nisn IS NOT NULL;
CREATE INDEX students_class_idx ON students (tenant_id, class_id) WHERE deleted_at IS NULL;
CREATE INDEX students_session_slot_idx ON students (tenant_id, session_slot_id)
    WHERE deleted_at IS NULL;
CREATE INDEX students_room_idx ON students (tenant_id, room_id) WHERE deleted_at IS NULL;

ALTER TABLE students ENABLE ROW LEVEL SECURITY;
ALTER TABLE students FORCE ROW LEVEL SECURITY;

CREATE POLICY tenant_isolation ON students
    TO ezcbt_app
    USING      (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid)
    WITH CHECK (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid);

-- Hapus hanya soft delete (BE §10.5); penghapusan permanen oleh job retensi atau pengakhiran tenant.
GRANT SELECT, INSERT, UPDATE ON students TO ezcbt_app;
