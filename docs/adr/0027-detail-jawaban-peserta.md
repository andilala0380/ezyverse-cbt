# ADR-0027 — Detail jawaban peserta dan kunci bagi pengawas

Tanggal: 2026-12-29
Tugas: F2-02.2
Mengubah: PRD 9 (`GET /admin/exams/:id/participants/:pid/answers` memakai izin `exams:monitor`)
Rujukan: Q-164 (jawaban (a)); PRD PRC-02, 3.3, QB-02, QB-15; BE §13.1, §13.4, §14; ADR-0006, ADR-0025; Q-132, Q-145

Aturan: AGENT.md §4.3. Agen hanya boleh mengusulkan (`Proposed`); status `Accepted` diberikan pemilik produk.

## Konteks

Pengawas membuka jawaban peserta selama ujian berlangsung. PRC-02 meminta status benar/salah per soal, sedangkan PRD 3.3 sengaja tidak membuka bank soal bagi pengawas dari luar sekolah. Penilaian (ADR-0006) memberi skor sebagian, tetapi v1.6 menandai jawaban yang benar sebagian sebagai *Salah*.

## Keputusan

- **Izin** `exams:monitor` pada ujian itu, sama dengan daftar peserta (ADR-0025). Peserta dari ujian lain dijawab `not_found` (`participant`).
- **Isi** sama dengan paper peserta itu: urutan soal dan opsi, wacana, sisi kanan menjodohkan, dan URL media yang berlaku 60 menit (BE §14). Soal yang dihapus dilewati. Tiap soal ditambah jawaban tersimpan dan tanda ragu-ragu.
- **Kunci** (`key`) hanya disertakan bila paket soal ujian itu terlihat oleh pemanggil menurut aturan bank soal: `questions:view`, dan bagi Guru hanya paket miliknya atau yang dibagikan kepadanya. Selain itu `keys_visible` bernilai `false` dan `key` selalu null. Bentuk `key` sama dengan bentuk jawabannya, kecuali PG dan Benar/Salah yang berupa daftar ID opsi. Uraian tidak punya kunci.
- **Status** berasal dari fungsi penilaian yang sama dengan submit:

| `result` | Arti |
| --- | --- |
| `correct` | skor penuh |
| `partial` | skor di antara 0 dan bobot |
| `wrong` | dijawab, skor 0 |
| `ungraded` | uraian yang dijawab; dinilai guru |
| null | belum dijawab atau dikosongkan |

- **`points` dan `weight`** disertakan per soal; `points` null untuk uraian dan soal yang belum dijawab. Penuh atau tidaknya skor ditentukan dari jumlah bagian yang tepat, bukan dari perbandingan pecahan.
- **Peserta yang belum pernah mulai:** 200 dengan daftar soal kosong. Peserta yang dikeluarkan tetap menampilkan jawabannya.
- **Jawaban, tanda ragu-ragu, dan status** satu soal dibaca dalam satu query, sehingga selalu cocok walau siswa sedang menjawab.

## Alternatif

- **Kunci bagi semua pemegang `exams:monitor` (Q-164 b).** Lebih sederhana, tetapi pengawas luar memegang kunci selama ujian.
- **Tanpa isi soal dan kunci seperti v1.6 (Q-164 c).** Paling tertutup, tetapi F2-02.4 tidak dapat menampilkan soal.
- **Memeriksa hak kunci dengan keputusan otorisasi biasa.** Setiap pembukaan oleh pengawas akan tercatat sebagai akses yang ditolak.

## Konsekuensi

- Status `correct` tetap memberi tahu pengawas bahwa jawaban siswa itu benar; PRC-02 memintanya.
- Dengan peran bawaan, Operator dan Admin Sekolah melihat kunci; Pengawas dan Proktor tidak.
- Layar (F2-02.4) dapat menandai jawaban benar sebagian, berbeda dari v1.6.

## Status

Accepted — disetujui pemilik produk pada 2026-12-29.
