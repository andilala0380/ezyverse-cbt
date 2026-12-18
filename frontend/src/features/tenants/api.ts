// API konsol platform (PRD PLT-01, PLT-04; Q-102, Q-104, Q-106). Hanya di host konsol.
import { api } from "@/shared/lib/api-client";
import type { components } from "@/shared/types/api";

export type Tenant = components["schemas"]["TenantResponse"];
export type Plan = components["schemas"]["PlanResponse"];
export type CreateTenantBody = components["schemas"]["CreateTenantRequest"];
export type CreatedTenant = components["schemas"]["CreateTenantResponse"];
export type UpdateTenantBody = components["schemas"]["UpdateTenantRequest"];
export type Impersonation = components["schemas"]["ImpersonateResponse"];

function need<T>(data: T | undefined): T {
  if (data === undefined) throw new Error("respons kosong");
  return data;
}

export async function listTenants(query: { status?: string; cursor?: string; limit: number }) {
  const { data } = await api.GET("/api/v1/platform/tenants", {
    params: { query: { status: query.status, cursor: query.cursor, limit: String(query.limit) } },
  });
  return need(data);
}

export async function listPlans() {
  const { data } = await api.GET("/api/v1/platform/plans");
  return need(data).items;
}

export async function createTenant(body: CreateTenantBody) {
  const { data } = await api.POST("/api/v1/platform/tenants", { body });
  return need(data);
}

export async function updateTenant(id: string, body: UpdateTenantBody) {
  const { data } = await api.PATCH("/api/v1/platform/tenants/{id}", {
    params: { path: { id } },
    body,
  });
  return need(data);
}

/** Token impersonasi tidak disimpan di cache query; langsung diserahkan ke tab tenant (Q-107). */
export async function impersonate(id: string, reason: string): Promise<Impersonation> {
  const { data } = await api.POST("/api/v1/platform/tenants/{id}/impersonate", {
    params: { path: { id } },
    body: { reason },
  });
  return need(data);
}
