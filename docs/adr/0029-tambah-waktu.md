# ADR-0029 — Tambah waktu untuk satu peserta atau sesi yang sedang berjalan

Tanggal: 2026-12-29
Tugas: F2-03.2
Mengubah: PRD 9 (`POST /admin/exams/:id/extend-time` memakai izin `participants:extend_time`; body dan isinya ditetapkan di sini); BE §6.2 (contoh `ExtendTime`: "semua" diperiksa pada ujian, bukan per peserta); BE §9.6 dan skema Cedar (`participants:extend_time` berlaku pada `Participant` dan `Exam`); BE §13.2 (`batas_jendela` mencakup tambahan waktu, Q-001)
Rujukan: Q-166 (jawaban (a)), Q-001; PRD PRC-04, PRC-12, STU-10, ABAC-05, 7.3, 8, 9; BE §13.2; ADR-0023, ADR-0024, ADR-0025

Aturan: AGENT.md §4.3. Agen hanya boleh mengusulkan (`Proposed`); status `Accepted` diberikan pemilik produk.

## Konteks

PRC-04 meminta tambahan waktu untuk satu atau semua peserta, tetapi tidak mengatur ujian dengan beberapa sesi. Di v1.6, "semua" berlaku untuk seluruh ujian, sehingga gangguan di satu sesi ikut memperpanjang sesi yang belum dibuka. `domain::exam_time` sudah menghitung tambahan waktu, tetapi semua pemanggilnya masih mengirim 0.

## Keputusan

- **Tabel `exam_time_extensions`:** `tenant_id`, `id`, `created_at`, `exam_id`, `session_slot_id`, `participant_id`, `minutes` (1–120), `reason` (paling banyak 200 karakter, boleh kosong), `created_by`. Tepat satu dari `session_slot_id` dan `participant_id` terisi. Aplikasi hanya boleh membaca dan menyisipkan; tambahan waktu tidak bisa diubah atau dihapus.
- **Tambahan seorang siswa** = jumlah baris untuk sesinya ditambah baris untuk dirinya. Penjumlahannya ditulis sekali, sebagai fungsi SQL `exam_extension_minutes`, dan dipakai semua query yang memerlukan batas waktu.
- **`POST /admin/exams/{id}/extend-time`** dengan header `Idempotency-Key` wajib (24 jam, Q-115) dan body `{participant_id}` atau `{all: true}`, ditambah `minutes` dan `reason` opsional. Tanpa sasaran atau dengan keduanya: `validation_failed`.
- **Satu peserta:** izin `participants:extend_time` diperiksa pada `Participant`, lengkap dengan sesi, ruang, dan kelasnya. Peserta `selesai` ditolak `invalid_transition` dengan `details.status`. Baris peserta dikunci saat diperiksa.
- **Semua:** izin diperiksa pada `Exam`, sehingga penugasan yang hanya satu ruang atau sesi ditolak. Satu baris dicatat per sesi yang sudah dibuka dan pengumpulannya belum ditutup (15 menit sesudah jendela, EXM-10). Tidak ada sesi seperti itu: `exam_not_open`.
- **Katalog izin:** satu izin boleh berlaku pada lebih dari satu jenis sumber daya. Sejauh ini hanya `participants:extend_time` (`Participant` dan `Exam`). Peran pemegangnya tidak berubah.
- **Respons** 200 `{processed, skipped: [{id, reason}]}` berisi ID peserta. Pada "semua", `processed` adalah peserta sesi itu yang belum `selesai`, dan yang `selesai` masuk `skipped` dengan alasan `finished`. Siswa yang belum pernah menekan *Mulai* belum punya ID peserta, sehingga tidak tercantum walaupun ikut mendapat tambahan.
- **Event `time_extension`** sesudah commit: `{exam_id, minutes, reason}`, ke kanal `user` untuk satu peserta atau `exam:{eid}:students` untuk semua. Tenggat tidak ikut dikirim karena berbeda tiap siswa; klien memuat ulang `state`. Pengiriman ulang dengan kunci yang sama tidak mengirim event lagi.
- **Yang ikut berubah:** *Mulai*, `state.deadline`, simpan jawaban, submit, `ends_at` di daftar ujian siswa, `deadline` di Live Monitoring, pencarian ujian saat login perangkat (ADR-0021), dan ujian aktif untuk status *Sudah Masuk* (ADR-0024).
- **Jejak pelaku** adalah baris `exam_time_extensions` itu sendiri (PRC-12), sama dengan ADR-0028.

## Alternatif

- **Seluruh ujian (Q-166 b).** Satu baris saja, tetapi sesi yang belum dibuka ikut mundur.
- **Per peserta yang sedang mengerjakan (Q-166 c).** Siswa yang belum menekan *Mulai* karena gangguan yang sama tidak mendapat tambahan.
- **Menggeser `exam_session_windows.ends_at`.** Tanpa tabel baru, tetapi jejaknya hilang saat ujian disimpan ulang dan durasi tiap siswa tidak ikut bertambah.
- **Mengirim tenggat baru di event.** Perlu satu event per siswa untuk tindakan "semua".

## Konsekuensi

- Seorang siswa yang belum pernah menekan *Mulai* tidak dapat ditambah waktunya sendirian; pilih "semua" atau tunggu ia mulai.
- Peserta yang sudah `selesai` tetap memperoleh tambahan sesinya bila ujiannya dibuka kembali (F2-03.3).
- Siswa yang dipindah sesi memakai tambahan sesi barunya; tambahan untuk dirinya sendiri tetap ikut.
- Jadwal sesi yang diubah sesudah ditambah waktunya tetap membawa tambahan itu.
- Pengawas lain melihat tenggat baru saat Live Monitoring dimuat ulang, karena katalog event tidak mengirim `time_extension` ke staf.
- F2-03.6 menampilkan pemberitahuan hanya bila tenggat di `state` memang berubah.

## Status

Accepted — disetujui pemilik produk pada 2026-12-29.
