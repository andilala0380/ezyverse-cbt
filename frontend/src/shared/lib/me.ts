// Profil, peran aktif, dan izin efektif sesi (FE §9): `GET /auth/me` dan pengalih peran
// `PUT /auth/session/roles` (PRD 3.3, Q-071, Q-077).
import { useMutation, useQuery, useQueryClient, type QueryClient } from "@tanstack/react-query";

import { api } from "@/shared/lib/api-client";
import { useSession } from "@/shared/lib/session";
import type { components } from "@/shared/types/api";

export type Me = components["schemas"]["MeResponse"];
export type SessionRole = components["schemas"]["SessionRoleResponse"];

export const ME_KEY = ["auth", "me"] as const;

async function fetchMe(): Promise<Me> {
  const { data } = await api.GET("/api/v1/auth/me");
  if (!data) throw new Error("respons /auth/me kosong");
  // Izin disalin ke store sebelum data dipakai, agar `useCan` tidak pernah melihat izin usang.
  useSession.getState().setPermissions(data.permissions.map((p) => p.key));
  return data;
}

/** Memuat `me`; dipasang sekali di batas sesi (`SessionScope`). */
export function useMe() {
  return useQuery({ queryKey: ME_KEY, queryFn: fetchMe, staleTime: Infinity, retry: false });
}

/** Membaca `me` yang sudah dimuat tanpa memicu request (header, komponen lain). */
export function useLoadedMe(): Me | undefined {
  return useQuery({ queryKey: ME_KEY, queryFn: fetchMe, enabled: false }).data;
}

/** Muat ulang `me` lalu buang cache query lain (FE §9: ganti peran dan `authz_changed`). */
export async function reloadAuthz(client: QueryClient): Promise<void> {
  await client.invalidateQueries({ queryKey: ME_KEY });
  await client.resetQueries({ predicate: (query) => query.queryKey[0] !== ME_KEY[0] });
}

/** Pengalih *Bertindak sebagai*: peran yang diaktifkan; peran lain dinonaktifkan. */
export function useSetSessionRoles() {
  const client = useQueryClient();
  return useMutation({
    mutationFn: async (roleIds: string[]) => {
      await api.PUT("/api/v1/auth/session/roles", { body: { role_ids: roleIds } });
    },
    onSuccess: () => reloadAuthz(client),
  });
}
