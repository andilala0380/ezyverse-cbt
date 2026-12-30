// API Live Monitoring (PRD PRC-01..08; F2-02.1, ADR-0025, ADR-0028..0031). Judul ujian diambil di sini karena fitur lain
// tidak boleh diimpor dari fitur ini (FE §20).
import { api } from "@/shared/lib/api-client";
import type { components } from "@/shared/types/api";

import type { AnswerValue } from "@/shared/lib/answer-value";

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

/** `answer` dan `key` berupa JSON bebas di OpenAPI; bentuknya di Q-145 dan ADR-0027. */
export type ReviewedQuestion = Omit<
  components["schemas"]["ReviewedQuestionResponse"],
  "answer" | "key"
> & { answer: AnswerValue; key: AnswerValue };
export type ParticipantAnswers = Omit<
  components["schemas"]["ParticipantAnswersResponse"],
  "questions"
> & { questions: ReviewedQuestion[] };

export async function getAnswers(exam: string, participant: string): Promise<ParticipantAnswers> {
  const { data } = await api.GET("/api/v1/admin/exams/{id}/participants/{pid}/answers", {
    params: { path: { id: exam, pid: participant } },
  });
  if (!data) throw new Error("respons kosong");
  return data as ParticipantAnswers;
}

const at = (exam: string, participant: string) => ({ path: { id: exam, pid: participant } });

export async function warn(exam: string, participant: string, message: string): Promise<void> {
  await api.POST("/api/v1/admin/exams/{id}/participants/{pid}/warn", {
    params: at(exam, participant),
    body: { message },
  });
}

export async function extendTime(
  exam: string,
  participant: string,
  body: { minutes: number; reason: string | null },
  key: string,
): Promise<void> {
  await api.POST("/api/v1/admin/exams/{id}/extend-time", {
    params: { path: { id: exam }, header: { "Idempotency-Key": key } },
    body: { participant_id: participant, ...body },
  });
}

export async function reopen(exam: string, participant: string, minutes: number): Promise<void> {
  await api.POST("/api/v1/admin/exams/{id}/participants/{pid}/reopen", {
    params: at(exam, participant),
    body: { minutes },
  });
}

export async function unblock(exam: string, participant: string): Promise<void> {
  await api.POST("/api/v1/admin/exams/{id}/participants/{pid}/unblock", {
    params: at(exam, participant),
  });
}

export async function forceSubmit(exam: string, participant: string): Promise<void> {
  await api.POST("/api/v1/admin/exams/{id}/participants/{pid}/force-submit", {
    params: at(exam, participant),
  });
}

export async function kick(exam: string, participant: string): Promise<void> {
  await api.POST("/api/v1/admin/exams/{id}/participants/{pid}/kick", {
    params: at(exam, participant),
  });
}

export async function getExamTitle(exam: string): Promise<string> {
  const { data } = await api.GET("/api/v1/admin/exams/{id}", { params: { path: { id: exam } } });
  if (!data) throw new Error("respons kosong");
  return data.title;
}
