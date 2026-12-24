// API ujian (PRD EXM-01..08; F1-08.1, F1-08.2) dan daftar pilihan untuk form ujian: mapel, jenis
// ujian, sesi, kelas, dan paket soal (Q-139 opsi a). Daftar pilihan diambil di sini karena fitur
// lain tidak boleh diimpor dari fitur ini (FE §20).
import { api } from "@/shared/lib/api-client";
import { collectAll, MAX_LIMIT } from "@/shared/lib/cursor";
import type { components } from "@/shared/types/api";

type Schemas = components["schemas"];
export type Exam = Schemas["ExamResponse"];
export type ExamBody = Schemas["CreateExamRequest"];
export type UpdateExamBody = Schemas["UpdateExamRequest"];
export type SchoolClass = Schemas["ClassResponse"];
export type CodedItem = Schemas["CodedItemResponse"];
export type SlotItem = Schemas["SlotItemResponse"];
export type QuestionPackage = Schemas["PackageResponse"];

function need<T>(data: T | undefined): T {
  if (data === undefined) throw new Error("respons kosong");
  return data;
}

const path = (id: string) => ({ params: { path: { id } } });

export async function listExams(query: { cursor?: string; limit: number }) {
  const { data } = await api.GET("/api/v1/admin/exams", {
    params: { query: { cursor: query.cursor, limit: String(query.limit) } },
  });
  return need(data);
}

export async function getExam(id: string) {
  return need((await api.GET("/api/v1/admin/exams/{id}", path(id))).data);
}

export async function createExam(body: ExamBody) {
  return need((await api.POST("/api/v1/admin/exams", { body })).data);
}

export async function updateExam(id: string, body: UpdateExamBody) {
  return need((await api.PUT("/api/v1/admin/exams/{id}", { ...path(id), body })).data);
}

export async function deleteExam(id: string) {
  await api.DELETE("/api/v1/admin/exams/{id}", path(id));
}

export async function listSubjects() {
  return need((await api.GET("/api/v1/admin/subjects")).data).items;
}

export async function listExamTypes() {
  return need((await api.GET("/api/v1/admin/exam-types")).data).items;
}

export async function listSessionSlots() {
  return need((await api.GET("/api/v1/admin/session-slots")).data).items;
}

export async function listClasses() {
  return need((await api.GET("/api/v1/admin/classes")).data).items;
}

/** Semua paket yang terlihat (mode Semua); disaring di browser menurut mapel dan jenis ujian. */
export async function listAllPackages() {
  return collectAll(async (cursor) => {
    const { data } = await api.GET("/api/v1/admin/question-packages", {
      params: { query: { cursor, limit: String(MAX_LIMIT) } },
    });
    return need(data);
  });
}
