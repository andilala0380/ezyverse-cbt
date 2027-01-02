// API akun guru dan staf (PRD MST-08, SET-05; Q-109, Q-142, Q-143).
import { api } from "@/shared/lib/api-client";
import { multipart, type Upload } from "@/shared/lib/import-job";
import type { components } from "@/shared/types/api";

type Schemas = components["schemas"];
export type Staff = Schemas["ListedStaffResponse"];
export type SavedStaff = Schemas["SavedStaffResponse"];
export type CreateStaffBody = Schemas["CreateStaffRequest"];
export type UpdateStaffBody = Schemas["UpdateStaffRequest"];

export type StaffFilter = {
  q?: string;
  role?: string;
  is_active?: string;
  login_locked?: string;
};

function need<T>(data: T | undefined): T {
  if (data === undefined) throw new Error("respons kosong");
  return data;
}

const path = (id: string) => ({ params: { path: { id } } });

export async function listStaff(query: StaffFilter & { cursor?: string; limit: number }) {
  const { data } = await api.GET("/api/v1/admin/system-users", {
    params: { query: { ...query, limit: String(query.limit) } },
  });
  return need(data);
}

export async function createStaff(body: CreateStaffBody) {
  return need((await api.POST("/api/v1/admin/system-users", { body })).data);
}

export async function updateStaff(id: string, body: UpdateStaffBody) {
  return need((await api.PATCH("/api/v1/admin/system-users/{id}", { ...path(id), body })).data);
}

export async function deleteStaff(id: string) {
  await api.DELETE("/api/v1/admin/system-users/{id}", path(id));
}

export async function importStaff(upload: Upload) {
  return need((await api.POST("/api/v1/admin/system-users/import", multipart(upload))).data).job_id;
}
