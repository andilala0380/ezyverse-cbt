// Otorisasi di UI (FE §9): hanya menyembunyikan menu dan tombol; server tetap memeriksa setiap aksi.
// Tidak ada pengecekan nama peran di komponen. Argumen `scope` menunggu bentuk `GET /auth/me` (Q-043).
import type { ReactNode } from "react";

import { useSession } from "@/shared/lib/session";

export function useCan(permission: string): boolean {
  return useSession((s) => s.permissions?.has(permission) ?? false);
}

export function CanRender({
  perm,
  children,
  fallback = null,
}: {
  perm: string;
  children: ReactNode;
  fallback?: ReactNode;
}) {
  return useCan(perm) ? children : fallback;
}
