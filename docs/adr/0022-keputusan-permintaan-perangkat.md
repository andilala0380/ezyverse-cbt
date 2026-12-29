# ADR-0022 — Keputusan pengawas atas permintaan perangkat

Tanggal: 2026-12-29
Tugas: F2-11.2
Mengubah: PRD 7.3 (pemicu `device_event`); katalog izin dan skema Cedar (sumber daya `devices:decide`)
Rujukan: Q-158 (jawaban (a)); PRD AUTH-04..07, PRC-09, PRC-12; ADR-0009; ADR-0021

Aturan: AGENT.md §4.3. Agen hanya boleh mengusulkan (`Proposed`); status `Accepted` diberikan pemilik produk.

## Konteks

Izin `devices:decide` diperiksa pada sumber daya `Participant`. Baris peserta baru ada setelah siswa menekan *Mulai*, sedangkan reset login sering diminta sebelum itu (ADR-0021). Permintaan seperti itu tidak punya sumber daya untuk diperiksa, sehingga tidak bisa diputuskan siapa pun.

PRD 7.3 menyebut empat pemicu `device_event`: login ditolak, minta pindah perangkat, minta reset login, dan pindah berhasil. Keputusan pengawas tidak termasuk, sehingga layar pengawas lain tetap menampilkan permintaan yang sudah diputuskan.

## Keputusan

- **`devices:decide` diperiksa pada `Exam`**, untuk `GET /admin/exams/{id}/device-requests` dan `POST /admin/exams/{id}/device-requests/decide`. Peran yang memegangnya tidak berubah: Proktor, Operator, dan Admin Sekolah.
- **`device_event` mendapat jenis `decided`**, dikirim sekali per aksi dan hanya ke `exam:{id}:staff`. Isinya hanya `kind` dan `exam_id`; penerima memuat ulang daftarnya. Event ini tidak dikirim ke topik `staff`, sehingga lonceng tidak berbunyi.
- **Siswa tidak dikirimi event.** Halaman login mencoba ulang tiap 5 detik (AUTH-06) dan mendapat hasilnya dari jawaban login.

## Alternatif

- **Tetap memakai `Participant` dan melewati pemeriksaan bila barisnya belum ada.** Membuat jalur otorisasi yang berbeda untuk permintaan yang sama.
- **Tanpa event (Q-158 b).** Dua pengawas dapat memutuskan permintaan yang sama; yang kedua baru tahu setelah menekan tombol.

## Konsekuensi

- Penugasan yang dibatasi ruang atau sesi tidak mencakup sebuah ujian utuh, sehingga belum bisa memutuskan permintaan perangkat. Ini baru terasa saat `proctor_scope = assigned_only` tersedia (ABAC-05), dan perlu ditinjau di tugas itu.
- Klien yang belum mengenal jenis `decided` mengabaikannya.

## Status

Accepted — disetujui pemilik produk pada 2026-12-29.
