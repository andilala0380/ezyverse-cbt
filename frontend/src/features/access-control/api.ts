// API Kontrol Akses (PRD 3.2–3.8, 9; F0-17, F0-28): kelola butuh `access:manage`, tinjauan dan
// simulasi butuh `access:review`.
import { api } from "@/shared/lib/api-client";
import { ACCOUNT_MAX_LIMIT, collectAll, MAX_LIMIT } from "@/shared/lib/cursor";
import type { components } from "@/shared/types/api";

type S = components["schemas"];
export type Role = S["RoleDetailResponse"];
export type RoleRef = S["RoleResponse"];
export type PermissionItem = S["PermissionItem"];
export type Assignment = S["ManagedAssignmentResponse"];
export type AssignBody = S["AssignRequest"];
export type Scope = S["ScopeResponse"];
export type Constraints = S["ConstraintsResponse"];
export type Policy = S["PolicyItem"];
export type Divergence = S["DivergenceResponse"];
export type ProctorScope = "all_exams" | "assigned_only";
export type PolicyMode = "off" | "shadow" | "enforce";
export type PermissionReview = S["PermissionReviewResponse"];
export type Holder = S["HolderResponse"];
export type UserAccess = S["UserAccessResponse"];
export type SimulateBody = S["SimulateRequest"];
export type Simulation = S["SimulationResponse"];
export type UserRef = S["UserResponse"];

function need<T>(data: T | undefined): T {
  if (data === undefined) throw new Error("respons kosong");
  return data;
}

export async function listRoles() {
  return need((await api.GET("/api/v1/admin/access/roles")).data).items;
}

export async function listPermissions() {
  return need((await api.GET("/api/v1/admin/access/permissions")).data).items;
}

export async function setRolePermissions(id: string, permissionKeys: string[]) {
  const { data } = await api.PUT("/api/v1/admin/access/roles/{id}/permissions", {
    params: { path: { id } },
    body: { permission_keys: permissionKeys },
  });
  return need(data);
}

export async function listAssignments(query: {
  user_id?: string;
  role_id?: string;
  cursor?: string;
  limit: number;
}) {
  const { data } = await api.GET("/api/v1/admin/access/assignments", {
    params: { query: { ...query, limit: String(query.limit) } },
  });
  return need(data);
}

/** Akun guru dan staf (F1-03.1), termasuk yang belum punya penugasan; butuh `users:view`. */
export async function listStaff() {
  return collectAll(async (cursor) => {
    const { data } = await api.GET("/api/v1/admin/system-users", {
      params: { query: { cursor, limit: String(ACCOUNT_MAX_LIMIT) } },
    });
    return need(data);
  });
}

export async function createAssignment(body: AssignBody) {
  return need((await api.POST("/api/v1/admin/access/assignments", { body })).data);
}

export async function deleteAssignment(id: string) {
  await api.DELETE("/api/v1/admin/access/assignments/{id}", { params: { path: { id } } });
}

export async function getConstraints() {
  return need((await api.GET("/api/v1/admin/access/constraints")).data);
}

export async function listPolicies() {
  return need((await api.GET("/api/v1/admin/access/policies")).data).items;
}

export async function setPolicyMode(id: string, mode: PolicyMode) {
  const { data } = await api.PATCH("/api/v1/admin/access/policies/{id}", {
    params: { path: { id } },
    body: { mode },
  });
  return need(data);
}

/** Terbaru dulu (Q-083); butuh `access:review`. */
export async function listDivergences(query: {
  policy_id?: string;
  cursor?: string;
  limit: number;
}) {
  const { data } = await api.GET("/api/v1/admin/access/divergences", {
    params: { query: { ...query, limit: String(query.limit) } },
  });
  return need(data);
}

// `proctor_scope` ada di rute pengaturan sekolah (ADR-0037): dibaca dengan `settings:view`, diubah
// dengan `settings:security`.

export async function getProctorScope() {
  return need((await api.GET("/api/v1/admin/settings")).data).proctor_scope;
}

export async function setProctorScope(scope: ProctorScope) {
  const { data } = await api.PUT("/api/v1/admin/settings", { body: { proctor_scope: scope } });
  return need(data).proctor_scope;
}

export async function reviewPermission(key: string, query: { cursor?: string; limit: number }) {
  const { data } = await api.GET("/api/v1/admin/access/review/permissions/{key}", {
    params: { path: { key }, query: { cursor: query.cursor, limit: String(query.limit) } },
  });
  return need(data);
}

export async function reviewUser(id: string) {
  const { data } = await api.GET("/api/v1/admin/access/review/users/{id}", {
    params: { path: { id } },
  });
  return need(data);
}

// Rujukan cakupan penugasan (Q-140 a): dimuat di fitur ini karena impor antar-fitur dilarang
// (FE §20). Ujian butuh `exams:view`; kelas, mapel, dan ruang butuh `master:view`.

/** Semua ujian, beserta jadwal sesinya (pemilih sesi cakupan `exam_session`). */
export async function listScopeExams() {
  return collectAll(async (cursor) => {
    const { data } = await api.GET("/api/v1/admin/exams", {
      params: { query: { cursor, limit: String(MAX_LIMIT) } },
    });
    return need(data);
  });
}

export async function listScopeClasses() {
  return need((await api.GET("/api/v1/admin/classes")).data).items;
}

export async function listScopeSubjects() {
  return need((await api.GET("/api/v1/admin/subjects")).data).items;
}

export async function listScopeRooms() {
  return need((await api.GET("/api/v1/admin/rooms")).data).items;
}

export type ScopeExam = Awaited<ReturnType<typeof listScopeExams>>[number];
export type ScopeClass = Awaited<ReturnType<typeof listScopeClasses>>[number];
export type ScopeSubject = Awaited<ReturnType<typeof listScopeSubjects>>[number];
export type ScopeRoom = Awaited<ReturnType<typeof listScopeRooms>>[number];

export async function simulate(body: SimulateBody) {
  return need((await api.POST("/api/v1/admin/access/simulate", { body })).data);
}
