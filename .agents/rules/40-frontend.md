---
trigger: glob
description: Aturan frontend Ezyverse CBT — React 19.3, TailAdmin 2.5 + shadcn/ui Base UI, i18n, halaman ujian offline, anggaran bundle.
globs: "frontend/**"
---

# Aturan frontend

Sumber lengkap: `docs/ARCHITECTURE-FRONTEND.md`.

## Komponen dan gaya (FE §5, §6, §16)

- Komponen interaktif dari `src/shared/ui`. Dilarang mengimpor `@base-ui/react` di `features/` atau `areas/`.
- TailAdmin hanya untuk shell (sidebar, header, layout) dan grafik. Halaman demo TailAdmin tidak boleh masuk repositori.
- Warna hanya lewat token di `src/styles/tokens.css`; tidak ada hex di komponen.
- Dilarang `window.alert`, `window.confirm`, `window.prompt`; gunakan `ConfirmDialog`.

## Data (FE §7, §9)

- `src/shared/types/api.d.ts` dan `events.d.ts` hasil generate: jangan diedit tangan; jalankan `pnpm gen:api`.
- Kunci query hanya di `features/<fitur>/queries.ts`.
- Menu dan tombol memakai `useCan` / `CanRender`; tidak ada pengecekan nama peran. Respons 403 server selalu ditampilkan.
- Fitur tidak boleh mengimpor fitur lain; pindahkan yang dipakai bersama ke `shared`.

## Teks (FE §14)

- Semua string UI lewat i18next, bahasa `id` dan `en` saja. Kunci `<namespace>.<area>.<item>` snake_case.
- Waktu ditampilkan dalam zona waktu tenant dari `bootstrap`.

## Halaman ujian siswa (FE §4, §11)

- Anggaran JS awal `/exam` < 250 KB gzip; jangan mengimpor TailAdmin, ApexCharts, `docx`, JSZip, atau TanStack Table di area `/exam`.
- Jawaban ditulis ke Dexie sebagai `pending` sebelum dikirim; antrean serial per soal; versi monoton.
- Timer memakai `server_now` + offset, bukan jam perangkat.

## Pemeriksaan sebelum menyerahkan

`pnpm lint` · `pnpm typecheck` · `pnpm test` · `pnpm build && pnpm size-check`
