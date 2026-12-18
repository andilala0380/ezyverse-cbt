// Otorisasi di UI (FE §9): hanya menyembunyikan menu dan tombol; server tetap memeriksa setiap aksi.
// Tidak ada pengecekan nama peran di komponen. Argumen `scope` menunggu bentuk `GET /auth/me` (Q-043).
import type { ReactNode } from "react";

import { useSession } from "@/shared/lib/session";

/** Daftar izin = cukup salah satu (mis. tab Tinjauan untuk `access:manage` atau `access:review`). */
export type Permission = string | readonly string[];

export function useCan(permission: Permission): boolean {
  return useSession((s) => {
    const keys = typeof permission === "string" ? [permission] : permission;
    return keys.some((key) => s.permissions?.has(key) ?? false);
  });
}

export function CanRender({
  perm,
  children,
  fallback = null,
}: {
  perm: Permission;
  children: ReactNode;
  fallback?: ReactNode;
}) {
  return useCan(perm) ? children : fallback;
}
