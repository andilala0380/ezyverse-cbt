# ADR-0026 — Progres jawaban digabung dan tidak memakai `seq`

Tanggal: 2026-12-29
Tugas: F2-01.2
Mengubah: PRD 7.3 (katalog bertambah `progress_batch`; `seq` boleh null); BE §11.4, §11.5; FE §10.3, §10.4
Rujukan: Q-162 (jawaban (a)); PRD PRC-01, 7.2, 7.4; ADR-0007 butir 3 dan 6; ADR-0025

Aturan: AGENT.md §4.3. Agen hanya boleh mengusulkan (`Proposed`); status `Accepted` diberikan pemilik produk.

## Konteks

Klien staf menganggap `seq` yang melompat sebagai event yang hilang, lalu memuat ulang seluruh daftar peserta (FE §10.3). Progres ditahan sampai 1 detik untuk digabung, sedangkan pelanggaran dan status di kanal yang sama diteruskan seketika. Dengan `seq` bersama, layar pengawas akan memuat ulang hampir tiap detik selama ujian.

## Keputusan

- **Tanpa `seq`.** Event progres diterbitkan tanpa menaikkan `seq` kanalnya, dengan `seq` null. Klien meneruskannya ke layar tanpa memeriksa celah.
- **Isi `participant_progress` dan `progress_batch` sama:** `{exam_id, participants: [{participant_id, student_id, answered, doubtful}]}`. Angkanya jumlah mutlak dengan definisi ADR-0025, dibaca dari PostgreSQL setelah jawaban di-commit.
- **Node pengirim** mencatat peserta yang jawabannya berubah di memori. Setiap 2 detik satu query menghitung progres semua peserta itu, lalu satu `participant_progress` per ujian diterbitkan. Jadi tiap peserta muncul paling banyak sekali per 2 detik per node, dan simpan jawaban tidak menunggu query atau Dragonfly.
- **Node staf** menggabungkan `participant_progress` per ujian dan mengirim satu `progress_batch` tiap 1 detik ke setiap koneksi yang melanggani ujian itu. Tiap peserta muncul sekali dengan angka terbarunya. `participant_progress` tidak diteruskan ke klien.
- **Kiriman jawaban yang tidak mengubah apa pun** (versi lama) tidak dihitung sebagai perubahan.
- **Gangguan:** bila query gagal, peserta itu dicoba lagi di putaran berikutnya. Bila Dragonfly gagal, event dibuang dan dicatat seperti event lain.
- **Node berhenti:** progres yang masih tertahan dikirim sekali setelah request terakhir selesai.

## Alternatif

- **`seq` berentang (Q-162 b).** Celah terdeteksi, tetapi batch harus dikirim sebelum event lain, sehingga batas 1 batch per detik tidak terjaga.
- **Kanal terpisah (Q-162 c).** Menambah kanal di PRD 7.2 dan dua langganan per layar.
- **Satu event dan satu query per peserta.** Pada 1.000 siswa yang menjawab bersamaan, ini berarti sampai 500 query dan 500 publish per detik; dengan penggabungan per ujian, satu query dan satu publish per 2 detik per node.

## Konsekuensi

- Angka di layar pengawas tertinggal paling lama sekitar 3 detik dari jawaban siswa.
- Progres yang hilang karena gangguan Dragonfly baru terkoreksi saat siswa itu menjawab lagi atau layar mengambil snapshot.
- Siswa yang request-nya dilayani dua node dalam 2 detik yang sama dapat menghasilkan dua event; penggabungan di node staf tetap menjaga satu batch per detik.
- Koneksi yang melanggani dua ujian menerima satu batch per ujian per detik.

## Status

Accepted — disetujui pemilik produk pada 2026-12-29.
