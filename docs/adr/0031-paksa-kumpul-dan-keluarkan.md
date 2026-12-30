# ADR-0031 — Paksa Kumpul dan Keluarkan

Tanggal: 2026-12-30
Tugas: F2-03.4
Mengubah: Q-145 (jawaban juga diterima selama 5 detik sesudah peserta dikeluarkan); PRD 8 dan BE §12 (kolom `exam_force_submits` ditetapkan di sini); PRD 9 (respons `participants/:pid/{force-submit,kick}`)
Rujukan: Q-168 (jawaban (a)), Q-130, Q-146; PRD STU-06, STU-13, PRC-07, PRC-08, PRC-12, 3.3, 7.3, 9; BE §8.3, §13.3, §13.5; FE §8; ADR-0016, ADR-0021, ADR-0030

Aturan: AGENT.md §4.3. Agen hanya boleh mengusulkan (`Proposed`); status `Accepted` diberikan pemilik produk.

## Konteks

STU-06 dan FE §8 meminta perangkat yang dikeluarkan mengirim jawaban yang tertunda dulu. ADR-0016 sudah menerima kiriman itu dari sesi yang dicabut, tetapi *Keluarkan* juga mengembalikan status ke `terjadwal`, sehingga simpan jawaban menolaknya (Q-145).

## Keputusan

- **`POST /admin/exams/{id}/participants/{pid}/force-submit`** dan **`…/kick`**, tanpa body dan tanpa `Idempotency-Key`. Hanya untuk peserta `berlangsung` atau `diblokir`; selain itu `invalid_transition` dengan `details.status`.
- **Respons** 200 `{participant_id, status}`: `selesai` atau `terjadwal`. Nilai tidak ikut dikirim.
- **Izin** `participants:force_submit` dan `participants:kick` diperiksa pada `Participant`, lengkap dengan sesi, ruang, dan kelasnya. `participants:force_submit` adalah izin sensitif, sehingga setiap pemakaiannya tercatat di `authz_decision_logs`.
- **Paksa Kumpul** menilai jawaban yang tersimpan di server dengan penilaian yang sama dengan submit (Q-146), di bawah kunci baris peserta. Bila siswa mengumpulkan bersamaan, yang mendapat kunci lebih dulu yang tercatat, dan yang lain ditolak. Batas waktu ujian tidak diperiksa.
- **Tabel `exam_force_submits`:** `tenant_id`, `id`, `created_at`, `exam_id`, `participant_id`, `actor_type` (`staff` atau `system`), `actor_id` (wajib untuk `staff`, kosong untuk `system`), `previous_status` (`berlangsung` atau `diblokir`), `reason` (kosong untuk `staff`, `time_over` untuk `system`). Aplikasi hanya boleh membaca dan menyisipkan. Barisnya ditulis dalam transaksi yang sama dengan perpindahan status.
- **Keluarkan** mengubah status ke `terjadwal` dan mencabut semua sesi siswa dalam satu transaksi. Perangkat ujian dari ujian lain tidak dilepas (ADR-0021). Waktu mulai, jawaban, urutan soal, dan strike tidak berubah; siswa melanjutkan lewat *Mulai* dengan waktu yang terus berjalan.
- **Jawaban terakhir sesudah Keluarkan:** simpan jawaban diterima selama 5 detik sejak peserta dikeluarkan dari `berlangsung`, sama dengan TTL ADR-0016. Batas waktu, kepemilikan, dan versi tetap diperiksa. Peserta yang dikeluarkan saat `diblokir` tidak mendapat kelonggaran, karena jawabannya sudah dikirim saat diblokir.
- **Event sesudah commit:** `force_submitted` atau `kick` dengan data `{exam_id}` ke kanal `user`, dan `participant_status` ke staf ujian. Pada *Keluarkan*, `kick` dikirim sebelum `force_logout`, karena koneksi ditutup sesudah `force_logout`.
- **Jejak pelaku** ada di `participant_status_history` (PRC-12).

## Alternatif

- **Paksa Kumpul juga menunggu jawaban terakhir (Q-168 b).** Nilai bisa berubah sesudah pengawas melihatnya, dan penilaian berjalan dua kali.
- **Tanpa kelonggaran (Q-168 c).** Seperti v1.6, tetapi jawaban terakhir siswa yang dikeluarkan hilang.
- **Menunda perubahan status 5 detik.** Pengawas menunggu, dan perubahannya hilang bila proses berhenti di antaranya.
- **Mencabut sesi lewat use case *Keluarkan sesi lama*.** Berjalan di transaksi terpisah, sehingga kegagalan di tengah meninggalkan sesi yang masih hidup atau status yang belum berubah.

## Konsekuensi

- Jawaban siswa yang sedang offline saat dipaksa kumpul tidak ikut dinilai. Perangkatnya menghapus salinan jawaban itu begitu tahu ujiannya selesai (ADR-0017), sehingga *Buka Kembali* juga tidak mengembalikannya.
- Siswa yang dikeluarkan saat diblokir dapat memulai lagi, tetapi terblokir lagi pada pelanggaran berikutnya.
- Siswa yang belum menekan *Mulai* dikeluarkan lewat *Keluarkan sesi lama* (AUTH-07).
- Paksa kumpul massal (F2-04.1) dan kumpul otomatis (F2-06.1) memakai tabel dan penilaian yang sama.

## Status

Accepted — disetujui pemilik produk pada 2026-12-30.
