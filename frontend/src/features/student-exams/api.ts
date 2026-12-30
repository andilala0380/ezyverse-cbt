// API ujian siswa (PRD STU-01..05, 12; Q-131, Q-133, Q-145, Q-146, Q-149): daftar, mulai dengan token,
// paper, state, simpan jawaban, submit, dan laporan anti-cheat (Q-134).
import { api } from "@/shared/lib/api-client";
import type { components } from "@/shared/types/api";

export type StudentExam = components["schemas"]["StudentExamResponse"];
export type StudentExams = components["schemas"]["StudentExamsResponse"];
export type StartedExam = components["schemas"]["StartExamResponse"];
export type Paper = components["schemas"]["PaperResponse"];
export type PaperQuestion = components["schemas"]["PaperQuestionResponse"];
export type PaperStudent = components["schemas"]["PaperStudentResponse"];
export type ExamState = components["schemas"]["ExamStateResponse"];
export type AnswerDraft = components["schemas"]["SyncAnswerRequest"];
export type SyncResult = components["schemas"]["SyncResultResponse"];
export type SubmittedExam = components["schemas"]["SubmitExamResponse"];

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

export async function getPaper(id: string): Promise<Paper> {
  const { data } = await api.GET("/api/v1/student/exams/{id}/paper", { params: { path: { id } } });
  return need(data);
}

export async function getExamState(id: string): Promise<ExamState> {
  const { data } = await api.GET("/api/v1/student/exams/{id}/state", { params: { path: { id } } });
  return need(data);
}

export async function saveAnswer(
  id: string,
  { question_id, ...body }: AnswerDraft,
): Promise<{ applied: boolean; version: number }> {
  const { data } = await api.PUT("/api/v1/student/exams/{id}/answers/{qid}", {
    params: { path: { id, qid: question_id } },
    body,
  });
  return need(data);
}

/** Paling banyak 200 jawaban per kiriman (FE §11.3). */
export async function syncAnswers(id: string, answers: AnswerDraft[]): Promise<SyncResult[]> {
  const { data } = await api.POST("/api/v1/student/exams/{id}/answers/sync", {
    params: { path: { id } },
    body: { answers },
  });
  return need(data).results;
}

type Report = { client_event_id: string; type: string; occurred_at: string };
export type ViolationReceipt = components["schemas"]["ViolationResponse"];
export type IndicatorReceipt = components["schemas"]["IndicatorResponse"];

/** Kiriman ulang dengan `client_event_id` yang sama tidak menambah strike (Q-134). */
export async function reportViolation(id: string, body: Report): Promise<ViolationReceipt> {
  const { data } = await api.POST("/api/v1/student/exams/{id}/violations", {
    params: { path: { id } },
    body,
  });
  return need(data);
}

export async function reportIndicator(id: string, body: Report): Promise<IndicatorReceipt> {
  const { data } = await api.POST("/api/v1/student/exams/{id}/indicators", {
    params: { path: { id } },
    body,
  });
  return need(data);
}

/** *Saya Mengerti* pada teguran pengawas; kiriman ulang tidak mengubah waktunya (ADR-0028). */
export async function acknowledgeWarning(id: string, warning: string): Promise<void> {
  await api.POST("/api/v1/student/exams/{id}/warnings/{wid}/ack", {
    params: { path: { id, wid: warning } },
  });
}

/** `key` sama untuk setiap kiriman ulang submit yang sama (Q-146). */
export async function submitExam(id: string, key: string): Promise<SubmittedExam> {
  const { data } = await api.POST("/api/v1/student/exams/{id}/submit", {
    params: { path: { id }, header: { "Idempotency-Key": key } },
  });
  return need(data);
}
