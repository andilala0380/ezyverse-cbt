-- F2-08.1: urutan waktu per ujian untuk Laporan Pelanggaran (PRD AUD-01; Q-175 opsi a).
-- Paksa kumpul, tambah waktu, dan permintaan perangkat sudah punya indeks per ujian.
CREATE INDEX exam_violations_exam_idx
    ON exam_violations (tenant_id, exam_id, created_at, id);
CREATE INDEX exam_focus_indicators_exam_idx
    ON exam_focus_indicators (tenant_id, exam_id, created_at, id);
CREATE INDEX exam_warnings_exam_idx
    ON exam_warnings (tenant_id, exam_id, created_at, id);
