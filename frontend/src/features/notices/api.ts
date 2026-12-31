import { api } from "@/shared/lib/api-client";
import type { components } from "@/shared/types/api";

type Schemas = components["schemas"];
export type Notification = Schemas["NotificationResponse"];
export type NotificationPage = Schemas["NotificationListResponse"];

const PAGE_SIZE = 20;

/** Isi lonceng, terbaru lebih dulu (ADR-0032). */
export async function listNotifications(cursor: string | null): Promise<NotificationPage> {
  const query = { limit: String(PAGE_SIZE), ...(cursor ? { cursor } : {}) };
  const { data } = await api.GET("/api/v1/admin/notifications", { params: { query } });
  if (!data) throw new Error("respons kosong");
  return data;
}

/** Menandai `upTo` dan semua yang lebih lama sudah dibaca. */
export async function markNotificationsRead(upTo: string): Promise<void> {
  await api.POST("/api/v1/admin/notifications/read", { body: { up_to: upTo } });
}

/** *Keluarkan sesi lama* (PRD AUTH-07). */
export async function endStudentSession(student: string): Promise<void> {
  await api.POST("/api/v1/admin/students/{id}/end-session", { params: { path: { id: student } } });
}
