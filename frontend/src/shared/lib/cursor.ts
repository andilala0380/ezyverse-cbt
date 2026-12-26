// Pagination cursor (PRD 9, FE §7.3): pilihan jumlah baris 10/25/50/100/Semua (PRD MST-10).
import { useState } from "react";

export const PAGE_SIZES = [10, 25, 50, 100, "all"] as const;
export type PageSize = (typeof PAGE_SIZES)[number];

/** Batas atas `limit` rute daftar (1–200); dipakai mode *Semua* untuk mengambil semua halaman. */
export const MAX_LIMIT = 200;

/** Batas atas `limit` daftar siswa dan akun staf (Q-114, Q-142), lebih kecil dari rute lain. */
export const ACCOUNT_MAX_LIMIT = 100;

export type Page<T> = { items: T[]; next_cursor?: string | null };

/**
 * Mode *Semua*: ambil halaman berikutnya sampai `next_cursor` kosong, mulai dari halaman pertama
 * atau dari cursor `start`.
 */
export async function collectAll<T>(
  fetchPage: (cursor: string | undefined) => Promise<Page<T>>,
  start?: string,
): Promise<T[]> {
  const items: T[] = [];
  let cursor = start;
  do {
    const page = await fetchPage(cursor);
    items.push(...page.items);
    cursor = page.next_cursor ?? undefined;
  } while (cursor);
  return items;
}

/** Posisi halaman cursor: tumpukan cursor halaman yang sudah dibuka, untuk tombol kembali. */
export function useCursorPager(initial: PageSize = 50) {
  const [pageSize, setSize] = useState<PageSize>(initial);
  const [stack, setStack] = useState<string[]>([]);
  return {
    pageSize,
    cursor: stack.at(-1),
    canPrev: stack.length > 0,
    setPageSize: (size: PageSize) => {
      setSize(size);
      setStack([]);
    },
    next: (cursor: string) => setStack((current) => [...current, cursor]),
    prev: () => setStack((current) => current.slice(0, -1)),
    reset: () => setStack([]),
  };
}

export type CursorPager = ReturnType<typeof useCursorPager>;

/**
 * Halaman dari daftar utuh yang sudah ada di browser (data master tanpa cursor server, Q-138):
 * cursor = offset baris, sehingga `useCursorPager` dan `DataTable` dipakai apa adanya.
 */
export function pageLocally<T>(
  items: readonly T[],
  pager: Pick<CursorPager, "pageSize" | "cursor">,
): { rows: T[]; nextCursor: string | null } {
  if (pager.pageSize === "all") return { rows: [...items], nextCursor: null };
  const offset = Number(pager.cursor ?? 0) || 0;
  const end = offset + pager.pageSize;
  return { rows: items.slice(offset, end), nextCursor: end < items.length ? String(end) : null };
}
