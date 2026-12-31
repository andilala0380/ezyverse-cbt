// API Laporan Pelanggaran (PRD AUD-01; Q-175, Q-176). Judul ujian, kelas, dan siswa diambil di sini
// karena impor antar-fitur dilarang (FE §20).
import { api } from "@/shared/lib/api-client";
import type { components } from "@/shared/types/api";

type Schemas = components["schemas"];
export type Entry = Schemas["TimelineEntryResponse"];
export type Kind = Entry["kind"];

/** Saringan yang sama untuk daftar dan ekspornya. */
export type ReportFilter = { kind?: string; class_id?: string; student_id?: string };

function need<T>(data: T | undefined): T {
  if (data === undefined) throw new Error("respons kosong");
  return data;
}

const path = (exam: string) => ({ path: { id: exam } });

export async function listEntries(
  exam: string,
  query: ReportFilter & { cursor?: string; limit: number },
) {
  const { data } = await api.GET("/api/v1/admin/exams/{id}/violations", {
    params: { ...path(exam), query },
  });
  return need(data);
}

/** Berkas Excel beserta nama dari `Content-Disposition`. */
export async function exportEntries(
  exam: string,
  body: ReportFilter,
): Promise<{ name: string; blob: Blob }> {
  const { data, response } = await api.POST("/api/v1/admin/exams/{id}/violations/export", {
    params: path(exam),
    body,
    parseAs: "blob",
  });
  const name = /filename="([^"]+)"/.exec(response.headers.get("Content-Disposition") ?? "")?.[1];
  return { name: name ?? "Laporan_Pelanggaran.xlsx", blob: need(data as Blob | undefined) };
}

export async function getExamTitle(exam: string): Promise<string> {
  const { data } = await api.GET("/api/v1/admin/exams/{id}", { params: path(exam) });
  return need(data).title;
}

export async function listClasses() {
  return need((await api.GET("/api/v1/admin/classes")).data).items;
}

export async function listStudents(query: { class_id: string; cursor?: string; limit: number }) {
  const { data } = await api.GET("/api/v1/admin/students", {
    params: { query: { ...query, limit: String(query.limit) } },
  });
  return need(data);
}
