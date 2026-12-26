// Kunci query dan hook fitur siswa (FE §7.3).
import { keepPreviousData, useQuery, useQueryClient } from "@tanstack/react-query";

import { ACCOUNT_MAX_LIMIT, collectAll, type PageSize } from "@/shared/lib/cursor";
import { fieldErrors } from "@/shared/lib/form";
import { masterListKey } from "@/shared/lib/master-key";

import {
  createSlot,
  listClasses,
  listSlots,
  listStudents,
  type SlotItem,
  type SlotKind,
  type StudentFilter,
} from "./api";

type ListParams = StudentFilter & { pageSize: PageSize; cursor?: string };

export const studentKeys = {
  lists: ["students", "list"] as const,
  list: (params: ListParams) => ["students", "list", params] as const,
};

export function useStudents({ pageSize, cursor, ...filter }: ListParams) {
  return useQuery({
    queryKey: studentKeys.list({ ...filter, pageSize, cursor }),
    queryFn: async () => {
      if (pageSize === "all") {
        const items = await collectAll((next) =>
          listStudents({ ...filter, cursor: next, limit: ACCOUNT_MAX_LIMIT }),
        );
        return { items, next_cursor: null };
      }
      return listStudents({ ...filter, cursor, limit: pageSize });
    },
    placeholderData: keepPreviousData,
  });
}

const OPTION_STALE = 30_000;

/** Kelas, sesi, dan ruang untuk saringan dan form. */
export function useStudentOptions() {
  const classes = useQuery({
    queryKey: masterListKey("classes"),
    queryFn: listClasses,
    staleTime: OPTION_STALE,
  });
  const sessionSlots = useQuery({
    queryKey: masterListKey("session_slots"),
    queryFn: () => listSlots("session_slots"),
    staleTime: OPTION_STALE,
  });
  const rooms = useQuery({
    queryKey: masterListKey("rooms"),
    queryFn: () => listSlots("rooms"),
    staleTime: OPTION_STALE,
  });
  return { classes, sessionSlots, rooms };
}

export type StudentOptions = ReturnType<typeof useStudentOptions>;

/**
 * Sesi atau ruang bernama `name`: dibuat tanpa kapasitas, atau yang sudah ada bila orang lain
 * lebih dulu membuatnya. Hasilnya langsung masuk daftar pilihan, sehingga percobaan simpan
 * berikutnya memakai entri yang sama.
 */
export function useEnsureSlot() {
  const client = useQueryClient();
  return async (kind: SlotKind, name: string): Promise<SlotItem> => {
    const key = masterListKey(kind);
    const same = (item: SlotItem) => item.name.toLowerCase() === name.toLowerCase();
    try {
      const created = await createSlot(kind, name);
      client.setQueryData<SlotItem[]>(key, (items = []) => [...items, created]);
      return created;
    } catch (error) {
      if (!fieldErrors(error).some((field) => field.code === "taken")) throw error;
      const items = await client.fetchQuery({ queryKey: key, queryFn: () => listSlots(kind) });
      const existing = items.find(same);
      if (!existing) throw error;
      return existing;
    }
  };
}
