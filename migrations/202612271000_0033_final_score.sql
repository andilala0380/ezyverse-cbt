-- F1-12.2: nilai akhir peserta (PRD RES-01, 02; BE §13.4; ADR-0006; Q-146 opsi a).
--
-- 0–100 tanpa pembulatan (`double precision` seperti v1.6, agar hasil hitung ulang sama persis).
-- Ditulis dalam transaksi yang sama dengan perpindahan ke `selesai` dan dikosongkan Buka Kembali.
-- NULL pada peserta `selesai` = belum dinilai, bukan nilai 0.
ALTER TABLE exam_participants
    ADD COLUMN final_score double precision
        CONSTRAINT exam_participants_final_score_check
        CHECK (final_score IS NULL
               OR (status = 'selesai' AND final_score BETWEEN 0 AND 100));
