// API pengaturan sekolah (PRD PRC-11, SET-02; Q-172).
import { api } from "@/shared/lib/api-client";
import type { components } from "@/shared/types/api";

type Schemas = components["schemas"];
export type Settings = Schemas["SettingsResponse"];
export type AutoSubmitPreview = Schemas["AutoSubmitPreviewResponse"];

function need<T>(data: T | undefined): T {
  if (data === undefined) throw new Error("respons kosong");
  return data;
}

export async function getSettings(): Promise<Settings> {
  return need((await api.GET("/api/v1/admin/settings")).data);
}

/** Field yang tidak dikirim tidak diubah. */
export async function updateSettings(body: Schemas["UpdateSettingsRequest"]): Promise<Settings> {
  return need((await api.PUT("/api/v1/admin/settings", { body })).data);
}

export async function getAutoSubmitPreview(): Promise<AutoSubmitPreview> {
  return need((await api.GET("/api/v1/admin/settings/auto-submit-preview")).data);
}
