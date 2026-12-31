# ADR-0033 — Isi event untuk kartu notifikasi staf

Tanggal: 2026-12-31
Tugas: F2-07.2
Mengubah: PRD 7.3 (penerima `device_event`); Q-134 (isi `violation`); ADR-0022 (`decided` juga dikirim ke kanal `staff`, dengan siswanya)
Rujukan: Q-174 (jawaban (a)); PRD NTF-01, NTF-02, NTF-03, NTF-04, 6.9, AUTH-07, 7.3; BE §11.3, §11.4; FE §10.4, §15, §16; Q-157, Q-158; ADR-0032

Aturan: AGENT.md §4.3. Agen hanya boleh mengusulkan (`Proposed`); status `Accepted` diberikan pemilik produk.

## Konteks

Kartu notifikasi tampil di semua halaman staf, tanpa daftar peserta di belakangnya. `violation` hanya memuat ID, sehingga kartunya tidak bisa menyebut siswanya. NTF-03 meminta permintaan izin bertahan sampai ditangani, tetapi `decided` hanya sampai ke staf ujian itu dan tidak menyebut siswanya.

## Keputusan

- **`violation`** ditambah `student_name`, `class_name`, `exam_title`, dan `blocked` (`true` bila pelanggaran ini memblokir siswa), di kedua kanalnya. Field yang ada tidak berubah.
- **`decided`** ditambah `student_ids`, yaitu siswa yang permintaannya diputuskan, dan dikirim ke `exam:{id}:staff` dan `staff`. Setujui atau tolak massal tetap satu event per kanal. Bila tidak ada yang diproses, tidak ada event. Event ini tidak disimpan di lonceng dan tidak berbunyi.
- **Bunyi:** pelanggaran, `account_in_use`, `approval_requested`, dan `reset_requested` berbagi satu gelombang per tab, paling sering sekali tiap 10 detik. `switched`, `decided`, dan `system_notice` tidak berbunyi.
- **Kartu perangkat** punya satu baris per siswa. Kejadian baru memperbarui barisnya, kecuali permintaan izin yang masih menunggu: baris itu hanya berubah karena `decided`, `switched`, atau permintaan yang lebih baru.
- ***Keluarkan sesi lama*** ada di baris `account_in_use`, dengan konfirmasi, bagi pemegang `students:end_session`. Rute dan auditnya sudah ada (F2-11.2).

## Alternatif

- **Kartu mengambil isinya dari `GET /admin/notifications` (Q-174 b).** Setiap staf yang terhubung mengirim permintaan REST selama pelanggaran beruntun, dan keputusan pengawas lain tetap tidak diketahui.
- **Seperti v1.6 (Q-174 c).** Permintaan yang sudah diputuskan tetap tampil sampai ditutup sendiri, dan pelanggaran tidak berbunyi.
- **Event baru untuk keputusan.** Tidak perlu: `decided` sudah ada dan klien mengabaikan `kind` yang tidak dikenalnya.

## Konsekuensi

- Nama siswa ikut di kanal `staff` untuk pelanggaran, seperti sudah berlaku untuk `device_event`. Kanal ini hanya untuk peran staf aktif di tenant yang sama.
- `decided` yang terlewat saat koneksi putus tidak menghapus barisnya; staf dapat menutupnya, dan panel di Live Monitoring tetap menjadi sumber yang benar.
- F2-09.3 perlu membatasi penerima kedua event ini menurut ujian atau ruang yang diawasi.

## Status

Accepted — disetujui pemilik produk pada 2026-12-31.
