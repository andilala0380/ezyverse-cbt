# ADR-0010 — Dependensi pendamping frontend dan pemisahan chunk `/exam` di Vite 8

Tanggal: 2026-12-05
Tugas: F0-23
Mengubah: ARCHITECTURE-FRONTEND.md §2 (tabel stack), §4 (kalimat `manualChunks`)

Aturan: AGENT.md §4.3. Agen hanya boleh mengusulkan (`Proposed`); status `Accepted` diberikan pemilik produk.

## Konteks

F0-23 membangun fondasi frontend dengan stack FE §2. Beberapa paket di FE §2 tidak bisa dipakai tanpa paket pendamping yang tidak tertulis di tabel, sedangkan FE §2 menyatakan "Paket di luar tabel ini memerlukan ADR" dan AGENT.md §8 melarang dependensi di luar daftar tanpa ADR.

Tiga hal lain muncul saat pemasangan:

1. `pnpm audit` (dijalankan CI job *Supply chain* tanpa ambang) menemukan 5 temuan *moderate* pada dependensi transitif alat build: `glob` dan `minimatch` (lewat `workbox-build` dan `i18next-parser`), `i18next` versi lama yang dibawa `i18next-parser`, dan `glob` 7 lewat `broccoli-plugin` → `rimraf` 3.
2. FE §4 meminta `vite.config.ts` memakai `manualChunks` agar TailAdmin, ApexCharts, `docx`, JSZip, dan TanStack Table tidak masuk chunk `/exam`. Vite 8 memakai Rolldown, dan di sana `output.manualChunks` sudah usang, diganti `output.codeSplitting.groups`. Uji di F0-23 menunjukkan grup untuk `layouts/tailadmin` ikut menarik dependensinya (React, Base UI) ke chunk grup (`includeDependenciesRecursively` bawaan `true`), sehingga chunk entri ikut mengimpor chunk TailAdmin dan `/exam` justru memuat TailAdmin. Mematikan opsi itu mensyaratkan `strictExecutionOrder` dan `preserveEntrySignatures` khusus agar chunk tidak rusak.
3. `eslint-plugin-jsx-a11y` 6.10.2 (versi terbaru) hanya mendukung ESLint ≤ 9, sedangkan ESLint 9 sudah ditandai *deprecated* oleh npm.

## Keputusan

**A. Paket pendamping yang diizinkan.**

| Paket | Versi F0-23 | Alasan |
| --- | --- | --- |
| `react-dom` | 19.3.1 | Renderer React 19.3 di browser |
| `react-i18next` | 18.0.3 | Pengikat i18next ke React (`useTranslation`, `I18nextProvider`) |
| `class-variance-authority`, `clsx`, `tailwind-merge` | 0.7.1, 2.1.1, 3.7.3 | Dipakai setiap komponen shadcn/ui dan TailAdmin 2.5.1 (`cn`, varian) |
| `tw-animate-css` | 1.4.0 | Animasi masuk/keluar komponen shadcn/ui Base UI di Tailwind v4 |
| `@vitejs/plugin-react`, `@tailwindcss/vite` | 6.3.1, 4.3.5 | Plugin Vite untuk React dan Tailwind v4 |
| `workbox-window` | 7.4.1 | *Peer* `vite-plugin-pwa` untuk `registerType: 'prompt'` (FE §12) |
| `@types/react`, `@types/react-dom`, `@types/node` | 19.3.3, 19.3.0, 26.6.11 | Tipe TypeScript `strict` |
| `@eslint/js`, `globals` | 9.39.5, 17.15.0 | Konfigurasi dasar ESLint flat config (FE §20) |
| `jsdom`, `@testing-library/dom` | 31.0.1, 10.4.2 | Lingkungan DOM Vitest dan *peer* Testing Library |

Komponen shadcn/ui diambil dari registry style `base-nova` dengan ikon TailAdmin, sehingga pustaka ikon (`lucide-react`) **tidak** ditambahkan.

**B. Override pnpm terbatas** di `frontend/pnpm-workspace.yaml`, hanya untuk rentang versi yang rentan: `glob@>=9 <14.0.6` → `^14.0.6`, `minimatch@>=7 <11.0.8` → `^11.0.8`, `i18next-parser>i18next` → `^27.2.10`, `broccoli-plugin>rimraf` → `^5.0.10` (`broccoli-plugin` hanya dipakai integrasi Broccoli `i18next-parser`, bukan CLI yang kita pakai). Hanya `esbuild` yang boleh menjalankan skrip install (`allowBuilds`). Override ditinjau dan dihapus begitu paket induknya memperbarui dependensi.

**C. Pengganti `manualChunks` (FE §4).** Setiap area tetap dimuat dengan `React.lazy`, dan pemecahan chunk dibiarkan otomatis. Plugin build `ezcbt-exam-chunk-guard` di `vite.config.ts` memeriksa semua chunk yang dimuat `/exam` dan `/login` (entri + impor statis), lalu menggagalkan build bila memuat `layouts/tailadmin`, `shared/ui/sidebar.tsx`, ApexCharts, `docx`, JSZip, atau TanStack Table. `size-check` tetap mengukur anggaran gzip FE §4 dari manifest Vite. Kalimat FE §4 dibaca: "`vite.config.ts` menjamin TailAdmin, ApexCharts, `docx`, JSZip, dan TanStack Table tidak masuk chunk `/exam`".

**D. ESLint 9.39** dipakai sampai `eslint-plugin-jsx-a11y` mendukung ESLint 10.

## Alternatif

- Menulis sendiri pengganti paket pendamping (misalnya `cn` tanpa `tailwind-merge`). Tidak dipilih: komponen shadcn/ui dan TailAdmin harus diubah, dan pembaruan TailAdmin per kuartal (FE §5) menjadi lebih sulit.
- `lucide-react` untuk ikon shadcn/ui. Tidak dipilih: satu dependensi lagi, padahal TailAdmin sudah membawa ikon yang sama.
- Menerima temuan `pnpm audit`, atau memberi ambang `--audit-level`. Tidak dipilih: melonggarkan pemeriksaan CI (AGENT.md §8).
- `codeSplitting.groups` dengan `includeDependenciesRecursively: false`, `strictExecutionOrder: true`, dan `preserveEntrySignatures` khusus. Tidak dipilih: lebih banyak opsi Rolldown yang rapuh, dan grup untuk pustaka yang bergantung pada React (misalnya `react-apexcharts`) tetap berisiko menarik React keluar dari chunk entri.
- ESLint 10 tanpa `eslint-plugin-jsx-a11y`. Tidak dipilih: FE §20 mewajibkan `jsx-a11y`.

## Konsekuensi

- Enam belas paket pendamping masuk `package.json`; semuanya diperbarui bersama pembaruan dependensi bulanan.
- `pnpm audit` bersih tanpa melonggarkan ambang; override harus diperiksa ulang tiap pembaruan.
- Penjaga chunk lebih ketat dari `manualChunks`: kebocoran ke `/exam` gagal saat build, bukan hanya terdeteksi lewat ukuran. Pustaka berat yang ditambahkan di tugas berikutnya cukup dimuat dari area atau fitur yang di-lazy.
- ESLint 9 tidak lagi menerima pembaruan fitur; peralihan ke ESLint 10 menjadi tugas tersendiri saat `jsx-a11y` siap.
- FE §2 dan §4 belum ditulis ulang. ADR ini yang berlaku (AGENT.md §1.1) sampai dokumen diperbarui lewat perubahan kontrak.

## Status

Accepted — disetujui pemilik produk pada 2026-12-05.
