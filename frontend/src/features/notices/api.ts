import { api } from "@/shared/lib/api-client";

/** *Keluarkan sesi lama* (PRD AUTH-07). */
export async function endStudentSession(student: string): Promise<void> {
  await api.POST("/api/v1/admin/students/{id}/end-session", { params: { path: { id: student } } });
}
