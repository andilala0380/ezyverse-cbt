# ADR-0025 — Daftar peserta Live Monitoring

Tanggal: 2026-12-29
Tugas: F2-02.1
Mengubah: PRD 9 (`GET /admin/exams/:id/participants` tanpa cursor, izin `exams:monitor`)
Rujukan: Q-161 (jawaban (a)); PRD PRC-01, 7.3, 7.4, AC-02, AC-03; BE §13.2; FE §10.3; Q-130, Q-131, Q-134, Q-145; ADR-0024

Aturan: AGENT.md §4.3. Agen hanya boleh mengusulkan (`Proposed`); status `Accepted` diberikan pemilik produk.

## Konteks

Layar Live Monitoring menerapkan event ke daftar yang sudah dimuat, dan mengambil ulang daftar itu saat `seq` melompat (FE §10.3). Dengan cursor, event untuk siswa di luar halaman yang dimuat tidak punya tempat, dan kartu ringkasan tidak bisa dihitung dari daftarnya. Status *Sudah Masuk* berasal dari presence di Dragonfly, sehingga tidak bisa disaring di PostgreSQL.

## Keputusan

- **Seluruh peserta dikirim sekaligus**, tanpa cursor, dengan izin `exams:monitor` pada ujian itu, sama dengan langganan kanalnya.
- **Daftar** berisi peserta terdaftar (Q-131) ditambah siapa pun yang sudah pernah mulai, sehingga siswa yang pindah kelas atau dinonaktifkan di tengah ujian tetap terpantau.
- **Saringan** opsional: `status`, `class_id`, dan `q` (nama, NISN, atau nama pengguna).
- **Ringkasan** berisi `total` dan lima status, dihitung setelah `class_id` dan `q` tetapi sebelum `status`. Angka tiap kartu karena itu selalu sama dengan jumlah baris saat status itu dipilih.
- **Progres:** `answered` = soal yang jawabannya tersimpan dan tidak kosong (bukan `null`, daftar kosong, objek kosong, atau teks kosong); `doubtful` = soal bertanda ragu-ragu; `question_count` = soal di paper peserta itu, atau soal ujian bila ia belum mulai.
- **Sisa waktu:** `deadline` dari `exam_time`, sama dengan layar siswa, hanya untuk `berlangsung` dan `diblokir`. `server_now` dan `strike_limit` ada di tingkat respons.
- **`strikes`** dihitung sejak buka blokir terakhir (AC-03), sama dengan yang dipakai untuk memblokir.
- **Dragonfly tidak tersedia:** daftar tetap dikirim dengan `presence_available` false dan `online` null. Siswa yang belum mulai dihitung `terjadwal`.

## Alternatif

- **Per halaman dengan cursor (Q-161 b).** Respons lebih kecil, tetapi semua presence tetap dibaca dan event untuk siswa di luar halaman hilang.
- **Tanpa saringan di server (Q-161 c).** Lebih sederhana, tetapi pemakai API lain tidak bisa menyaring.
- **Menampilkan alamat IP seperti v1.6 (Q-161 d).** PRD tidak memintanya, dan IP adalah data pribadi.

## Konsekuensi

- Ukuran respons mengikuti jumlah peserta. Jumlah query tetap berapa pun pesertanya.
- Saat realtime terputus, layar memuat ulang seluruh daftar tiap 10 detik (PRD 7.4). Bebannya diukur di uji beban (F1-16.1), yang masih menunggu server.
- Tambahan waktu (F2-03.2) harus masuk ke `deadline` di sini dan di layar siswa lewat fungsi yang sama.

## Status

Accepted — disetujui pemilik produk pada 2026-12-29.
