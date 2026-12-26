// Kunci query dan hook fitur guru/staf (FE §7.3).
import { keepPreviousData, useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { ACCOUNT_MAX_LIMIT, collectAll, type PageSize } from "@/shared/lib/cursor";

import { listStaff, type SavedStaff, type StaffFilter } from "./api";

type ListParams = StaffFilter & { pageSize: PageSize; cursor?: string };

export const staffKeys = {
  all: ["staff"] as const,
  list: (params: ListParams) => ["staff", "list", params] as const,
};

export function useStaff({ pageSize, cursor, ...filter }: ListParams) {
  return useQuery({
    queryKey: staffKeys.list({ ...filter, pageSize, cursor }),
    queryFn: async () => {
      if (pageSize === "all") {
        const items = await collectAll((next) =>
          listStaff({ ...filter, cursor: next, limit: ACCOUNT_MAX_LIMIT }),
        );
        return { items, next_cursor: null };
      }
      return listStaff({ ...filter, cursor, limit: pageSize });
    },
    placeholderData: keepPreviousData,
  });
}

/** Simpan akun. Respons bisa memuat password buatan server: tidak disimpan di cache mutation. */
export function useSaveStaff<A>(run: (args: A) => Promise<SavedStaff>) {
  const client = useQueryClient();
  return useMutation({
    mutationFn: run,
    gcTime: 0,
    onSuccess: () => client.invalidateQueries({ queryKey: staffKeys.all }),
  });
}
