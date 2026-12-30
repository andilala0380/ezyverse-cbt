-- F2-03.3: penanda pelanggaran saat blokir dibuka dan ujian dibuka kembali (PRD AC-03, PRC-05,
-- PRC-06; Q-167 opsi a, ADR-0030). Isi pelanggaran tetap tidak bisa diubah atau dihapus aplikasi.

GRANT UPDATE (resolved_at, resolved_by, unblocked_at, unblocked_by) ON exam_violations TO ezcbt_app;
