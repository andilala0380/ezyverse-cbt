// Kunci query dan hook Kontrol Akses (FE §7.2). Perubahan penugasan atau izin peran membuang
// cache seluruh fitur, karena jawaban tinjauan ikut berubah.
import { keepPreviousData, useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { collectAll, MAX_LIMIT, type PageSize } from "@/shared/lib/cursor";

import {
  createAssignment,
  deleteAssignment,
  getConstraints,
  listAssignments,
  listPermissions,
  listPolicies,
  listRoles,
  listScopeClasses,
  listScopeExams,
  listScopeRooms,
  listScopeSubjects,
  reviewPermission,
  reviewUser,
  setRolePermissions,
  simulate,
  type AssignBody,
  type SimulateBody,
  type UserRef,
} from "./api";

type ListParams = { pageSize: PageSize; cursor?: string };
type AssignmentFilter = { userId: string | null; roleId: string | null };

export const accessKeys = {
  all: ["access"] as const,
  roles: ["access", "roles"] as const,
  permissions: ["access", "permissions"] as const,
  assignments: (params: AssignmentFilter & ListParams) =>
    ["access", "assignments", params] as const,
  users: ["access", "users"] as const,
  constraints: ["access", "constraints"] as const,
  policies: ["access", "policies"] as const,
  whoCan: (params: { key: string } & ListParams) => ["access", "who-can", params] as const,
  userAccess: (id: string) => ["access", "user-access", { id }] as const,
  scopeRefs: (kind: ScopeRefKind) => ["access", "scope-refs", kind] as const,
};

type ScopeRefKind = "exams" | "classes" | "subjects" | "rooms";

const SCOPE_REF_STALE = 60_000;

/** Daftar rujukan cakupan (Q-140 a); `enabled` = pemanggil punya izin lihat daftar itu. */
export function useScopeExams(enabled: boolean) {
  return useQuery({
    queryKey: accessKeys.scopeRefs("exams"),
    queryFn: listScopeExams,
    enabled,
    staleTime: SCOPE_REF_STALE,
  });
}

export function useScopeClasses(enabled: boolean) {
  return useQuery({
    queryKey: accessKeys.scopeRefs("classes"),
    queryFn: listScopeClasses,
    enabled,
    staleTime: SCOPE_REF_STALE,
  });
}

export function useScopeSubjects(enabled: boolean) {
  return useQuery({
    queryKey: accessKeys.scopeRefs("subjects"),
    queryFn: listScopeSubjects,
    enabled,
    staleTime: SCOPE_REF_STALE,
  });
}

export function useScopeRooms(enabled: boolean) {
  return useQuery({
    queryKey: accessKeys.scopeRefs("rooms"),
    queryFn: listScopeRooms,
    enabled,
    staleTime: SCOPE_REF_STALE,
  });
}

export function useRoles(enabled = true) {
  return useQuery({ queryKey: accessKeys.roles, queryFn: listRoles, enabled });
}

export function usePermissionCatalog(enabled: boolean) {
  return useQuery({ queryKey: accessKeys.permissions, queryFn: listPermissions, enabled });
}

export function useAssignments(params: AssignmentFilter & ListParams) {
  return useQuery({
    queryKey: accessKeys.assignments(params),
    queryFn: async () => {
      const filter = { user_id: params.userId ?? undefined, role_id: params.roleId ?? undefined };
      if (params.pageSize === "all") {
        const items = await collectAll((cursor) =>
          listAssignments({ ...filter, cursor, limit: MAX_LIMIT }),
        );
        return { items, next_cursor: null };
      }
      return listAssignments({ ...filter, cursor: params.cursor, limit: params.pageSize });
    },
    placeholderData: keepPreviousData,
  });
}

/**
 * Pengguna yang dapat dipilih (Q-108 a): pengguna unik dari semua halaman penugasan, urut
 * username. Pengguna tanpa penugasan menunggu rute daftar staf F1-03.
 */
export function useAssignableUsers(enabled: boolean) {
  return useQuery({
    queryKey: accessKeys.users,
    enabled,
    queryFn: async () => {
      const items = await collectAll((cursor) => listAssignments({ cursor, limit: MAX_LIMIT }));
      const users = new Map<string, UserRef>();
      for (const item of items) users.set(item.user.id, item.user);
      return [...users.values()].sort((a, b) => a.username.localeCompare(b.username));
    },
  });
}

export function useConstraints() {
  return useQuery({ queryKey: accessKeys.constraints, queryFn: getConstraints });
}

export function usePolicies() {
  return useQuery({ queryKey: accessKeys.policies, queryFn: listPolicies });
}

export function useWhoCan(params: { key: string | null } & ListParams) {
  const { key } = params;
  return useQuery({
    queryKey: accessKeys.whoCan({ ...params, key: key ?? "" }),
    enabled: !!key,
    queryFn: async () => {
      if (!key) throw new Error("izin belum dipilih");
      if (params.pageSize === "all") {
        const first = await reviewPermission(key, { limit: MAX_LIMIT });
        const rest = first.next_cursor
          ? await collectAll(
              (cursor) => reviewPermission(key, { cursor, limit: MAX_LIMIT }),
              first.next_cursor,
            )
          : [];
        return { ...first, items: [...first.items, ...rest], next_cursor: null };
      }
      return reviewPermission(key, { cursor: params.cursor, limit: params.pageSize });
    },
    placeholderData: keepPreviousData,
  });
}

export function useUserAccess(id: string | null) {
  return useQuery({
    queryKey: accessKeys.userAccess(id ?? ""),
    enabled: !!id,
    queryFn: () => {
      if (!id) throw new Error("pengguna belum dipilih");
      return reviewUser(id);
    },
  });
}

function useInvalidateAccess() {
  const client = useQueryClient();
  return () => client.invalidateQueries({ queryKey: accessKeys.all });
}

export function useSetRolePermissions() {
  const invalidate = useInvalidateAccess();
  return useMutation({
    mutationFn: ({ id, keys }: { id: string; keys: string[] }) => setRolePermissions(id, keys),
    onSuccess: invalidate,
  });
}

export function useCreateAssignment() {
  const invalidate = useInvalidateAccess();
  return useMutation({
    mutationFn: (body: AssignBody) => createAssignment(body),
    onSuccess: invalidate,
  });
}

/** Simulasi tidak mengubah data; hasilnya hanya ada di state mutation. */
export function useSimulate() {
  return useMutation({ mutationFn: (body: SimulateBody) => simulate(body) });
}

export function useDeleteAssignment() {
  const invalidate = useInvalidateAccess();
  return useMutation({ mutationFn: (id: string) => deleteAssignment(id), onSuccess: invalidate });
}
