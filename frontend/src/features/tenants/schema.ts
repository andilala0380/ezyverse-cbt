// Skema form tenant (FE §17). Nilai pilihan mengikuti PRD 4 dan TenantResponse; format slug dan
// NPSN diperiksa server (`validation_failed`).
import { z } from "zod";

export const TENANT_STATUSES = ["trial", "active", "suspended", "terminated"] as const;
export type TenantStatus = (typeof TENANT_STATUSES)[number];

/** Transisi status yang sah (Q-104); server tetap memeriksa (`invalid_transition`). */
export const NEXT_STATUSES: Record<TenantStatus, readonly TenantStatus[]> = {
  trial: ["active", "suspended", "terminated"],
  active: ["suspended", "terminated"],
  suspended: ["active", "terminated"],
  terminated: [],
};

export function isTenantStatus(value: string): value is TenantStatus {
  return (TENANT_STATUSES as readonly string[]).includes(value);
}

export const EDUCATION_LEVELS = ["sd", "smp", "sma", "smk"] as const;
export const TIMEZONES = ["Asia/Jakarta", "Asia/Makassar", "Asia/Jayapura"] as const;

const required = z.string().trim().min(1, "required");

export const tenantProfileSchema = z.object({
  name: required,
  education_level: z.enum(EDUCATION_LEVELS, "required"),
  timezone: z.enum(TIMEZONES, "required"),
  plan_id: required,
});

export const createTenantSchema = tenantProfileSchema.extend({
  slug: required,
  npsn: required,
  admin_username: required,
});

export type TenantProfileValues = z.infer<typeof tenantProfileSchema>;
export type CreateTenantValues = z.infer<typeof createTenantSchema>;
