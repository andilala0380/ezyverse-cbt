// API ujian siswa (PRD STU-01, 02; Q-131, Q-133): daftar ujian dan mulai dengan token.
import { api } from "@/shared/lib/api-client";
import type { components } from "@/shared/types/api";

export type StudentExam = components["schemas"]["StudentExamResponse"];
export type StudentExams = components["schemas"]["StudentExamsResponse"];
export type StartedExam = components["schemas"]["StartExamResponse"];

function need<T>(data: T | undefined): T {
  if (data === undefined) throw new Error("respons kosong");
  return data;
}

export async function listStudentExams(): Promise<StudentExams> {
  const { data } = await api.GET("/api/v1/student/exams");
  return need(data);
}

export async function startExam(id: string, token: string): Promise<StartedExam> {
  const { data } = await api.POST("/api/v1/student/exams/{id}/start", {
    params: { path: { id } },
    body: { token },
  });
  return need(data);
}
