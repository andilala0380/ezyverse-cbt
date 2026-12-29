// API Live Monitoring (PRD PRC-01; F2-02.1, ADR-0025). Judul ujian diambil di sini karena fitur lain
// tidak boleh diimpor dari fitur ini (FE §20).
import { api } from "@/shared/lib/api-client";
import type { components } from "@/shared/types/api";

export type ParticipantsResponse = components["schemas"]["ParticipantsResponse"];
export type Participant = components["schemas"]["MonitoredParticipantResponse"];

/** Seluruh peserta sekaligus; saringan dan ringkasan dihitung di browser agar mengikuti event. */
export async function listParticipants(exam: string): Promise<ParticipantsResponse> {
  const { data } = await api.GET("/api/v1/admin/exams/{id}/participants", {
    params: { path: { id: exam } },
  });
  if (!data) throw new Error("respons kosong");
  return data;
}

export async function getExamTitle(exam: string): Promise<string> {
  const { data } = await api.GET("/api/v1/admin/exams/{id}", { params: { path: { id: exam } } });
  if (!data) throw new Error("respons kosong");
  return data.title;
}
