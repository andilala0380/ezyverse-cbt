# ADR-0023 — Langganan kanal ujian

Tanggal: 2026-12-29
Tugas: F2-01.1
Mengubah: PRD 7.3 (event antar node `exam_joined`); BE §11.3 (balasan `subscribed`, kanal siswa saat menyambung ulang)
Rujukan: Q-159 (jawaban (a)); PRD 7.1, 7.2; BE §9.8, §11.3; ADR-0007; Q-084, Q-086, Q-088

Aturan: AGENT.md §4.3. Agen hanya boleh mengusulkan (`Proposed`); status `Accepted` diberikan pemilik produk.

## Konteks

BE §11.3 mengikutkan peserta ke `exam:{eid}:students` saat ia memulai ujian. *Mulai* adalah permintaan REST yang bisa dilayani node lain daripada pemegang soketnya, dan tidak ada event yang memberi tahu node itu.

Langganan staf yang ditolak dibalas `error` (Q-088), tetapi yang berhasil tidak dibalas. Event yang terbit di antara snapshot dan langganan hilang tanpa jejak, karena klien belum punya `seq` pertama untuk dibandingkan.

## Keputusan

- **Event antar node `exam_joined`** `{ user_id, exam_id }` dikirim ke `t:{tid}:internal` setelah *Mulai* tersimpan, juga saat siswa melanjutkan ujian. Node yang memegang soket siswa itu mengikutkannya ke `exam:{eid}:students`. Kanal internal tidak pernah diteruskan ke klien.
- **Saat menyambung**, siswa langsung mengikuti semua ujian yang sudah ia mulai dan jendela pengumpulannya masih terbuka, termasuk yang sudah dikumpulkan. Daftarnya dibaca setelah kanal internal dilanggani, sehingga *Mulai* yang terjadi bersamaan tidak terlewat. Keanggotaan berakhir saat koneksi ditutup.
- **Langganan staf yang berhasil** dibalas `{ "type": "subscribed", "topic", "at", "data": {} }`, tanpa `tenant_id` dan `seq`, setelah kanalnya aktif di node itu. Klien mengambil snapshot sesudahnya.
- **Langganan yang dicabut** diberi tahu dengan `error` `forbidden` untuk topik itu, lalu dilepas. Koneksi tetap terbuka. Galat evaluasi diperlakukan sebagai penolakan (BE §9.8).
- **Ujian yang tidak ada atau milik tenant lain** dijawab `forbidden`, sama dengan ujian yang tidak berhak diawasi, sehingga keberadaannya tidak terungkap.

## Alternatif

- **Tanpa balasan `subscribed` (Q-159 b).** Celah antara snapshot dan langganan tetap ada.
- **Siswa mengikuti semua ujian yang mendaftarkannya saat menyambung (Q-159 c).** Tidak butuh event antar node, tetapi berbeda dari BE §11.3 dan peserta susulan tidak ikut sampai menyambung ulang.
- **Mengirim `exam_joined` ke kanal pengguna.** Hanya node pemegang soket yang menerimanya, tetapi event teknis ini ikut diteruskan ke klien.

## Konsekuensi

- Setiap *Mulai* menghasilkan satu pesan kecil ke semua node yang melayani tenant itu.
- Upaya terbaik, seperti event lain: bila Dragonfly tidak tersedia saat *Mulai*, siswa baru mengikuti kanal ujian setelah menyambung ulang. Tambah waktu untuk semua karena itu juga harus terlihat lewat REST (F2-03.2).
- *Buka Kembali* (F2-03.3) setelah jendela pengumpulan berakhir perlu mengirim `exam_joined` lagi.

## Status

Accepted — disetujui pemilik produk pada 2026-12-29.
