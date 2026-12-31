# ADR-0035 — Batas waktu penugasan pengawas dan konflik kepentingan

Tanggal: 2026-12-31
Tugas: F2-09.2
Mengubah: PRD 3.5 (ABAC-06 tidak menutup dokumen sesudah ujian); BE §9.6 (teks ABAC-06 dan ABAC-07)
Rujukan: Q-178 (jawaban (a)); PRD 3.2, 3.4, 3.5, 3.8, ADM-04; BE §9.6, §9.7; Q-059, Q-129; ADR-0029, ADR-0034

Aturan: AGENT.md §4.3. Agen hanya boleh mengusulkan (`Proposed`); status `Accepted` diberikan pemilik produk.

## Konteks

PRD 3.5 menyebut penugasan aktif 30 menit sebelum sampai 60 menit setelah jendela sesinya, tanpa menjelaskan ujian bersesi banyak dan tanpa membedakan pengawasan langsung dari dokumen. Berita Acara dan Laporan Pelanggaran biasanya diselesaikan sesudah ujian. ABAC-07 tidak menyebut siapa yang dibatasi.

## Keputusan

- **ABAC-06** membatasi penugasan bercakupan ujian, sesi, atau ruang pada grup `proctoring_actions`:

  ```cedar
  @id("ABAC-06")
  forbid (principal, action in Action::"proctoring_actions", resource)
  when { !context.assignment_window_ok }
  unless {
    action == Action::"violations:view" &&
      (context.granted_via_curriculum_branch ||
       (resource is Exam && resource.owner == principal))
  };
  ```

- **Jendelanya**, termasuk awal dan tidak termasuk akhir, `[mulai − before, selesai + after)`:
  - aksi atas satu siswa: sesi siswa itu;
  - aksi atas seluruh ujian: dari sesi pertama sampai sesi terakhir, tanpa jeda; bagi penugasan sesi, sesi yang ditugaskan;
  - `selesai` sudah termasuk Tambah Waktu (`exam_extension_minutes`, ADR-0029).
- **Laporan Pelanggaran, Daftar Hadir, dan Berita Acara** (`violations:view`, `administration:*`) hanya memakai batas awal.
- **`assignment_window_ok`** dihitung di Rust dari `proctor_assignment_before_minutes` dan `proctor_assignment_after_minutes`. Nilainya selalu benar bagi Operator ke atas, dan bagi penugasan sekolah selama `proctor_scope = all_exams`. Saat `assigned_only`, penugasan sekolah tidak ikut dihitung, sehingga tidak dapat memperpanjang penugasan ujian yang sudah berakhir.
- **ABAC-07** melarang pemilik paket soal mengawasi ujian yang memakai paketnya, dengan cakupan penugasan apa pun:

  ```cedar
  @id("ABAC-07")
  forbid (principal, action in Action::"proctoring_actions", resource)
  when { context.conflict_of_interest && !context.granted_via_admin_branch }
  unless {
    action == Action::"violations:view" &&
      (context.granted_via_curriculum_branch ||
       (resource is Exam && resource.owner == principal))
  };
  ```

- **Mode bawaan:** ABAC-06 `shadow`, ABAC-07 `off`.
- **Jendela dan pemilik paket dibaca `CedarAuthorizer`** di transaksi keputusan yang sama, hanya untuk aksi pengawasan. Pemanggil `Authorizer` tidak berubah, dan simulasi memakai perhitungan yang sama.

## Alternatif

- **Dokumen ikut ditutup (Q-178 b).** Sesuai bunyi PRD, tetapi Berita Acara keesokan harinya harus diisi Operator.
- **Ditutup di jeda antarsesi (Q-178 c).** Pengawas kehilangan Live Monitoring di antara sesi pagi dan siang.
- **Jendela dikirim oleh setiap use case.** Setiap pemanggil harus memuat jadwal dan tambahan waktu, dan yang terlewat menjadi celah.

## Konsekuensi

- Setiap aksi pengawasan menambah satu query kecil ke database.
- Penugasan yang jendelanya berakhir tidak menghentikan langganan yang sudah berjalan; itu F2-09.3.
- ABAC-07 terpisah dari larangan menugaskan pemilik paket (Q-129); keduanya bawaan mati dan dapat dinyalakan sendiri-sendiri.

## Status

Accepted — disetujui pemilik produk pada 2026-12-31.
