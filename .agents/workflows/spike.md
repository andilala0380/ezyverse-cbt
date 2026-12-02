---
description: Jalankan spike teknis dari TASKLIST (contoh /spike S-01) dan hasilkan ADR berstatus Proposed beserta bukti pengukuran.
---

# /spike <ID>

Spike adalah eksperimen untuk mengambil keputusan, bukan kode produksi.

1. Baca baris `<ID>` di `docs/TASKLIST.md` §2, rujukan di dokumen arsitektur, dan butir verifikasi terkait (BE §20 `V-xx`, FE §21 `FV-xx`).
2. Bila spike berstatus `BLOCKED`, laporkan pertanyaannya dan berhenti.
3. Buat branch `spike/<ID>-<deskripsi>`. Branch ini **tidak** akan di-merge ke `main`.
4. Buat Implementation Plan berisi: hipotesis, kriteria lulus (salin dari TASKLIST), skenario uji, cara mengukur, opsi yang dibandingkan. Tunggu persetujuan.
5. Bangun prototipe sekecil mungkin di folder `spikes/<ID>/`. Tidak perlu mengikuti DoD produksi, tetapi tetap tanpa data pribadi nyata dan tanpa rahasia di repositori.
6. Jalankan pengukuran. Simpan keluaran mentah di `spikes/<ID>/results/`.
7. Tulis `docs/adr/NNNN-<ID>-<judul>.md` (nomor ADR berikutnya) dengan bagian: Konteks, Opsi, Hasil pengukuran (tabel angka), Keputusan yang diusulkan, Konsekuensi, Status `Proposed`.
8. Commit ADR ke branch terpisah `docs/<ID>-adr` dari `main`, agar ADR bisa di-merge tanpa kode prototipe.
9. Walkthrough: ringkasan angka utama dibandingkan kriteria lulus, dan rekomendasi. Status ADR menjadi `Accepted` hanya oleh pemilik produk.
