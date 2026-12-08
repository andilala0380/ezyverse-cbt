// ABAC-03 (PRD 3.5, Q-066): tenant ditangguhkan, semua penulisan ditolak kecuali simpan jawaban dan
// submit ujian yang sedang berjalan. Aksi baca tetap diizinkan. Penolakannya dijawab
// `tenant_suspended`.
@id("ABAC-03")
forbid (principal, action in Action::"tenant_writes", resource)
when { context.tenant_status == "suspended" }
unless { action in Action::"exam_runtime_writes" };
