# ADR-0034 — Cakupan pengawasan saat `assigned_only`

Tanggal: 2026-12-31
Tugas: F2-09.1
Mengubah: BE §9.6 (teks ABAC-05); ADR-0022 (keputusan perangkat bagi penugasan ruang atau sesi); isi F2-09.3
Rujukan: Q-177 (jawaban (a)); PRD 3.2, 3.3, 3.5, 3.8, ABAC-05, AUTH-07, PRC-13; BE §9.3, §9.6, §9.7, §11.3; Q-065, Q-157, ADR-0009

Aturan: AGENT.md §4.3. Agen hanya boleh mengusulkan (`Proposed`); status `Accepted` diberikan pemilik produk.

## Konteks

ABAC-05 di BE §9.6 hanya mengecualikan cabang Operator dan Admin Sekolah. `violations:view` termasuk grup pengawasan, sehingga Koordinator Kurikulum, Guru, dan Support ditolak membuka Laporan Pelanggaran. `students:end_session` diperiksa pada akun siswa, yang tidak pernah cocok dengan penugasan ujian, sesi, atau ruang. Penugasan ruang atau sesi juga tidak mencakup sebuah ujian utuh, sehingga semua halaman pengawasan menjawab 403.

## Keputusan

- **Teks ABAC-05:**

  ```cedar
  @id("ABAC-05")
  forbid (principal, action in Action::"proctoring_actions", resource)
  when { context.proctor_scope == "assigned_only"
         && !context.granted_via_admin_branch
         && !context.grant_scope_kinds.containsAny(["exam", "exam_session", "exam_room"]) }
  unless {
    principal.impersonating ||
    (action == Action::"violations:view" &&
       (context.granted_via_curriculum_branch ||
        (resource is Exam && resource.owner == principal)))
  };
  ```

  Koordinator Kurikulum tetap melihat semua Laporan Pelanggaran, Guru hanya laporan ujian buatannya, dan Support tetap dapat melihat. Peran Support hanya memegang izin baca, sehingga pengecualian impersonasi tidak membuka penulisan apa pun.
- **Mode bawaan ABAC-05 `shadow`** (PRD 3.8). Mode ini tidak terkunci, sehingga dapat diubah per tenant.
- ***Keluarkan sesi lama*** (`students:end_session`) memakai ujian siswa saat itu, beserta sesi dan ruangnya, sebagai cakupan. Ujian itu ditentukan seperti pada pengajuan reset login (Q-157): yang sedang dikerjakan, atau ujian hari itu yang belum berakhir. Tanpa ujian seperti itu, hanya penugasan bercakupan tenant yang berlaku.
- **Penugasan ruang atau sesi** kelak membuka halaman pengawasan yang isinya hanya siswa ruang atau sesi itu. Sampai saringannya selesai di F2-09.3, halaman itu tetap menjawab 403. F2-09.3 diperluas dengan detail jawaban, permintaan perangkat, dan Laporan Pelanggaran.
- ***Tambah Waktu* untuk semua peserta** membutuhkan penugasan satu ujian penuh. Penugasan ruang atau sesi menambah waktu per peserta.
- **Nilai `proctor_scope`** di database menjadi `all_exams` dan `assigned_only`, sesuai PRD 3.3. Nilai lama `all` diganti lewat migrasi.

## Alternatif

- **Guru tetap melihat laporan semua ujian (Q-177 b).** Paling dekat dengan v1.6, tetapi Guru tanpa penugasan tetap melihat pelanggaran di ujian yang tidak ia buat maupun awasi.
- **Teks BE apa adanya (Q-177 c).** Koordinator kehilangan laporan yang dijanjikan PRD 3.2, dan PRC-13 tidak terpenuhi bagi penugasan ruang.
- **Mengeluarkan `violations:view` dari grup pengawasan.** Pengawas tanpa penugasan tetap dapat membuka laporan semua ujian, berlawanan dengan PRD 3.2.

## Konsekuensi

- Selama `proctor_scope = all_exams`, ABAC-05 tidak pernah menolak dan tidak menghasilkan divergensi.
- Proktor yang ditugaskan per ujian, sesi, atau ruang kini dapat memakai *Keluarkan sesi lama* untuk siswanya, apa pun nilai `proctor_scope`. Sebelumnya selalu ditolak.
- Dengan kebijakan `shadow` bawaan, setiap keputusan dievaluasi dua kali. Batas p99 1 ms (BE §9.6) diukur ulang di F2-09.1.
- ABAC-06 (F2-09.2) memakai cakupan ujian yang sama untuk *Keluarkan sesi lama*.

## Status

Accepted — disetujui pemilik produk pada 2026-12-31.
