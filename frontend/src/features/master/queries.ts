// Kunci query dan hook data master (FE §7.2): `staleTime` 30 detik untuk data master (FE §7).
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { masterListKey } from "@/shared/lib/master-key";

import type { MasterEntity, MasterTabKey } from "./entities";

export const masterKeys = {
  all: ["master"] as const,
  list: (key: MasterTabKey) => masterListKey(key),
};

const STALE_MS = 30_000;

export function useMasterList<T extends { id: string }>(entity: MasterEntity<T>) {
  return useQuery({
    queryKey: masterKeys.list(entity.key),
    queryFn: entity.list,
    staleTime: STALE_MS,
  });
}

/** Mutasi apa pun pada satu entitas; daftar entitas itu dimuat ulang setelahnya. */
export function useMasterMutation<A>(key: MasterTabKey, run: (args: A) => Promise<unknown>) {
  const client = useQueryClient();
  return useMutation({
    mutationFn: run,
    onSettled: () => client.invalidateQueries({ queryKey: masterKeys.list(key) }),
  });
}
