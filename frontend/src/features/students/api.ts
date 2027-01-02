// API siswa (PRD MST-01..03, MST-05; Q-114, Q-144) dan data master yang dirujuknya. Rujukan master
// dimuat di fitur ini karena impor antar-fitur dilarang (FE §20).
import { api } from "@/shared/lib/api-client";
import { multipart, type Upload } from "@/shared/lib/import-job";
import type { components } from "@/shared/types/api";

type Schemas = components["schemas"];
export type Student = Schemas["ListedStudentResponse"];
export type SchoolClass = Schemas["ClassResponse"];
export type SlotItem = Schemas["SlotItemResponse"];
export type CreateStudentBody = Schemas["CreateStudentRequest"];
export type UpdateStudentBody = Schemas["UpdateStudentRequest"];

/** Rujukan bernama yang dapat dibuat dari form siswa. */
export type SlotKind = "session_slots" | "rooms";

export type StudentFilter = {
  q?: string;
  class_id?: string;
  session_slot_id?: string;
  room_id?: string;
  login_locked?: string;
};

function need<T>(data: T | undefined): T {
  if (data === undefined) throw new Error("respons kosong");
  return data;
}

const path = (id: string) => ({ params: { path: { id } } });

export async function listStudents(query: StudentFilter & { cursor?: string; limit: number }) {
  const { data } = await api.GET("/api/v1/admin/students", {
    params: { query: { ...query, limit: String(query.limit) } },
  });
  return need(data);
}

export async function createStudent(body: CreateStudentBody) {
  return need((await api.POST("/api/v1/admin/students", { body })).data);
}

export async function updateStudent(id: string, body: UpdateStudentBody) {
  return need((await api.PATCH("/api/v1/admin/students/{id}", { ...path(id), body })).data);
}

export async function deleteStudent(id: string) {
  await api.DELETE("/api/v1/admin/students/{id}", path(id));
}

/** Password Kartu Login baru (AUTH-10); `key` yang sama tidak menggantinya dua kali. */
export async function resetPasswords(students: string[], key: string) {
  const { data } = await api.POST("/api/v1/admin/students/credentials/reset", {
    params: { header: { "Idempotency-Key": key } },
    body: { student_ids: students },
  });
  return need(data);
}

export async function importStudents(upload: Upload) {
  return need((await api.POST("/api/v1/admin/students/import", multipart(upload))).data).job_id;
}

export async function importPhotos(upload: Upload) {
  return need((await api.POST("/api/v1/admin/students/photos", multipart(upload))).data).job_id;
}

export async function listClasses() {
  return need((await api.GET("/api/v1/admin/classes")).data).items;
}

export async function listSlots(kind: SlotKind): Promise<SlotItem[]> {
  const { data } =
    kind === "rooms"
      ? await api.GET("/api/v1/admin/rooms")
      : await api.GET("/api/v1/admin/session-slots");
  return need(data).items;
}

export async function createSlot(kind: SlotKind, name: string): Promise<SlotItem> {
  const { data } =
    kind === "rooms"
      ? await api.POST("/api/v1/admin/rooms", { body: { name } })
      : await api.POST("/api/v1/admin/session-slots", { body: { name } });
  return need(data);
}
