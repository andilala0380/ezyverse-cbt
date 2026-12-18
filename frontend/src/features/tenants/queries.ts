// Kunci query dan hook konsol tenant (FE §7.2).
import { keepPreviousData, useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { collectAll, MAX_LIMIT, type PageSize } from "@/shared/lib/cursor";

import {
  createTenant,
  listPlans,
  listTenants,
  updateTenant,
  type CreateTenantBody,
  type UpdateTenantBody,
} from "./api";

export const tenantKeys = {
  all: ["tenants"] as const,
  list: (params: { status: string | null; pageSize: PageSize; cursor?: string }) =>
    ["tenants", "list", params] as const,
  plans: ["tenants", "plans"] as const,
};

export function useTenants(params: { status: string | null; pageSize: PageSize; cursor?: string }) {
  return useQuery({
    queryKey: tenantKeys.list(params),
    queryFn: async () => {
      const status = params.status ?? undefined;
      if (params.pageSize === "all") {
        const items = await collectAll((cursor) =>
          listTenants({ status, cursor, limit: MAX_LIMIT }),
        );
        return { items, next_cursor: null };
      }
      return listTenants({ status, cursor: params.cursor, limit: params.pageSize });
    },
    placeholderData: keepPreviousData,
  });
}

export function usePlans() {
  return useQuery({ queryKey: tenantKeys.plans, queryFn: listPlans });
}

export function useCreateTenant() {
  const client = useQueryClient();
  return useMutation({
    mutationFn: (body: CreateTenantBody) => createTenant(body),
    // Respons memuat password admin pertama (Q-102): tidak disimpan di cache mutation.
    gcTime: 0,
    onSuccess: () => client.invalidateQueries({ queryKey: tenantKeys.all }),
  });
}

export function useUpdateTenant() {
  const client = useQueryClient();
  return useMutation({
    mutationFn: ({ id, body }: { id: string; body: UpdateTenantBody }) => updateTenant(id, body),
    onSuccess: () => client.invalidateQueries({ queryKey: tenantKeys.all }),
  });
}
