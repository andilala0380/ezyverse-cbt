# ADR-0024 — Pemeriksaan status *Sudah Masuk* tiap 10 detik

Tanggal: 2026-12-29
Tugas: F2-01.3
Mengubah: BE §12 (`presence_status_sweep` tidak memakai tabel `jobs`); isi `participant_status` (Q-131); kunci Dragonfly baru
Rujukan: Q-160 (jawaban (a)); PRD PRC-01, 6.5, 7.3, 7.4; BE §11.7, §12; Q-049, Q-130, Q-131

Aturan: AGENT.md §4.3. Agen hanya boleh mengusulkan (`Proposed`); status `Accepted` diberikan pemilik produk.

## Konteks

*Sudah Masuk* berarti siswa tersambung dan statusnya masih `terjadwal`. Status itu tidak disimpan di PostgreSQL (Q-130), jadi perubahannya harus dideteksi dengan membandingkan presence dari waktu ke waktu. BE §11.7 meminta pemeriksaan ringan tiap 10 detik per ujian aktif, tetapi `job_schedules` hanya bisa per menit (Q-049), dan siswa yang belum mulai umumnya belum punya `participant_id`.

## Keputusan

- **Ujian aktif:** ada jendela sesinya yang mulai paling lama 30 menit lagi dan belum berakhir, menurut jam database. Semua peserta ujian itu yang masih `terjadwal` ikut diperiksa.
- **Isi `participant_status`** tetap `{participant_id, exam_id, student_id, status}`. Nilai `status` bertambah `sudah_login`, dan `participant_id` null bila siswa belum punya baris peserta. Klien mencocokkan lewat `student_id`.
- **Penjadwalan:** pengatur waktu di proses worker, tanpa tabel `jobs`. Setiap putaran 10 detik, satu worker mengerjakan satu tenant dengan mengambil kunci `t:{tid}:presence_sweep:{putaran}` (TTL 30 detik).
- **Hanya perubahan yang dikirim.** Siswa yang terakhir diumumkan *Sudah Masuk* disimpan di set `t:{tid}:exam:{eid}:logged_in` (TTL 24 jam). Satu skrip Lua membaca presence, membandingkannya dengan set itu, memperbarui set, dan mengembalikan yang berubah. Karena atomik, dua worker yang berjalan bersamaan tidak mengumumkan perubahan yang sama.
- **Bersamaan dengan *Mulai*:** setelah mengirim perubahan, worker membaca ulang status siswa yang berubah. Bila siswa itu ternyata sudah mulai, status sebenarnya dikirim lagi, sehingga layar tidak tertinggal di *Sudah Masuk*.
- **Dragonfly tidak tersedia:** putaran itu dilewati dan dicatat. Siswa tidak dianggap keluar.

## Alternatif

- **Ujian aktif sejak awal hari pelaksanaannya (Q-160 b).** Beban pemeriksaan berjalan sepanjang hari.
- **Satu baris `jobs` per ujian per 10 detik (Q-160 c).** Menambah 6 baris per menit per ujian, dan pembersihan tabel itu belum ada.
- **Membuat baris `exam_participants` saat siswa terdeteksi masuk (Q-160 d).** Presence jadi menulis ke PostgreSQL.

## Konsekuensi

- Siswa yang menutup halaman tampil *Belum Masuk* paling lama sekitar 55 detik kemudian: TTL presence 45 detik ditambah satu putaran.
- Di luar masa aktif, layar pengawas hanya diperbarui saat dimuat ulang.
- Upaya terbaik, seperti event lain: worker yang mati tepat setelah skrip berjalan bisa melewatkan satu event. Snapshot REST tetap benar karena membaca presence langsung.
- Bila data Dragonfly hilang, siswa yang masih tersambung diumumkan sekali lagi.
- Tambahan waktu (F2-03.2) harus ikut memperpanjang masa aktif bila memperpanjang jendela sesi.

## Status

Accepted — disetujui pemilik produk pada 2026-12-29.
