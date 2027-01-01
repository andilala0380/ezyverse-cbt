# ADR-0037 — Sekolah menegakkan penugasan pengawas dalam dua langkah

Tanggal: 2027-01-01
Tugas: F2-09.4
Mengubah: FE §19 alur 7 (dua langkah); menambah perintah `ezcbt-migrator policy-shadow` ke perintah migrator yang ada
Rujukan: Q-180 (jawaban (a)), Q-083, Q-098, Q-172; PRD 3.3, 3.7, 3.8, 3.9, 9, SET-04, AUD-02, ABAC-04; BE §9.7, §9.8; FE §9; ADR-0034, ADR-0035, ADR-0036

Aturan: AGENT.md §4.3. Agen hanya boleh mengusulkan (`Proposed`); status `Accepted` diberikan pemilik produk.

## Konteks

FE §19 alur 7 menganggap memilih `assigned_only` langsung menutup akses. PRD 3.8 mewajibkan kebijakan baru berjalan `shadow` dulu, dan divergensi ABAC-05 baru muncul setelah `assigned_only` dipilih. Semua pengawas hasil migrasi v1.6 bercakupan seluruh sekolah, sehingga penegakan langsung mengunci mereka semua. Mode kebijakan sudah dapat diubah lewat API, tetapi belum dari layar, dan platform tidak punya jalannya (ABAC-04).

## Keputusan

- **Langkah 1, cakupan.** `proctor_scope` ditambahkan ke `GET /admin/settings` dan, sebagai field opsional, ke `PUT /admin/settings` (izin `settings:security`; nilai lain → 422 `validation_failed`, `proctor_scope`: `invalid`). Perubahannya dicatat di audit sebagai `{from, to}`, menaikkan `authz_epoch` dalam transaksi yang sama, lalu mem-publish `authz_changed` (BE §9.8). Mode kebijakan tidak ikut berubah.
- **Langkah 2, mode.** ABAC-05, 06, dan 07 diubah lewat `PATCH /admin/access/policies/{id}` yang sudah ada.
- **Layar**, di tab *Kebijakan* halaman *Kontrol Akses*:
  - Kartu *Cakupan pengawas* dengan pilihan *Semua ujian* dan *Hanya yang ditugaskan*, serta keterangan keadaan sebenarnya: semua ujian, baru dicatat, atau sudah ditegakkan.
  - Mode kebijakan yang tidak terkunci dapat diubah. `enforce` selalu lewat konfirmasi yang menampilkan divergensi terbaru kebijakan itu dan menganjurkan percobaan satu periode ujian. Mode lain langsung berlaku.
  - Bila ABAC-05 sudah `enforce`, memilih *Hanya yang ditugaskan* juga lewat konfirmasi, karena langsung menolak.
  - Daftar divergensi dari `GET /admin/access/divergences` (Q-083), dapat disaring per kebijakan.
- **Platform** memakai `ezcbt-migrator policy-shadow <tenant_id> <policy_id>` lewat `DATABASE_URL`. Perintah ini hanya dapat memasang `shadow`, menolak kebijakan terkunci dan tenant atau kebijakan yang tidak dikenal, menaikkan `authz_epoch`, dan dicatat di `audit_logs` tenant dengan aktor sistem.
- **Alur 7 menjadi:** admin memilih *Hanya yang ditugaskan* → pengawas tanpa penugasan tetap masuk dan divergensinya tercatat → admin menegakkan ABAC-05 → pengawas itu kehilangan akses ke panel ujian → admin mengembalikan ke `shadow` → aksesnya kembali.

## Alternatif

- **Satu langkah (Q-180 b).** Sesuai bunyi alur 7 semula, tetapi tanpa masa percobaan (PRD 3.8).
- **Sistem memaksa lama percobaan (Q-180 c).** Butuh angka yang tidak tertulis, dan menghalangi sekolah yang baru mulai tanpa pengawas lama.
- **Rute platform untuk mode kebijakan.** Menambah API dan layar di konsol platform untuk keadaan darurat yang jarang; dapat menyusul bila dibutuhkan.

## Konsekuensi

- Sekolah dapat menegakkan kebijakan tanpa masa percobaan; konfirmasi hanya menganjurkannya.
- Divergensi mencatat akses yang dicoba, bukan semua pengawas yang akan terdampak. Pengawas yang belum membuka apa pun tidak muncul di sana.
- `policy-shadow` tidak mem-publish `authz_changed`, karena migrator tidak terhubung ke Dragonfly. Permintaan berikutnya langsung memakai mode baru, sebab epoch dibaca dari database.
- Angka 30/60 menit ABAC-06 belum dapat diubah dari layar; itu parameter template di Tahap C.

## Status

Accepted — disetujui pemilik produk pada 2027-01-01.
