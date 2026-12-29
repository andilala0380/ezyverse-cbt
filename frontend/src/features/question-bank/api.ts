// API bank soal (F1-05.1..F1-05.4, F1-06.1) dan daftar pilihan mapel serta jenis ujian untuk form
// paket. Daftar pilihan diambil di sini karena fitur lain tidak boleh diimpor (FE §20).
import { api } from "@/shared/lib/api-client";
import type { components } from "@/shared/types/api";

type Schemas = components["schemas"];
export type QuestionPackage = Schemas["PackageResponse"];
export type PackageBody = Schemas["CreatePackageRequest"];
export type Question = Schemas["QuestionResponse"];
export type QuestionBody = Schemas["QuestionRequest"];
export type QuestionSummary = Schemas["QuestionSummaryResponse"];
export type Passage = Schemas["PassageResponse"];
export type PassageBody = { title: string; content: string };
export type Media = Schemas["MediaResponse"];
export type CodedItem = Schemas["CodedItemResponse"];
export type BulkBody = Schemas["BulkQuestionsRequest"];
export type PackageShare = Schemas["PackageShareResponse"];
export type ShareRecipient = Schemas["ShareRecipientResponse"];

function need<T>(data: T | undefined): T {
  if (data === undefined) throw new Error("respons kosong");
  return data;
}

const path = (id: string) => ({ params: { path: { id } } });
const questionPath = (id: string, questionId: string) => ({
  params: { path: { id, question_id: questionId } },
});

export async function listPackages(query: { q?: string; cursor?: string; limit: number }) {
  const { data } = await api.GET("/api/v1/admin/question-packages", {
    params: { query: { ...query, limit: String(query.limit) } },
  });
  return need(data);
}

export async function getPackage(id: string) {
  return need((await api.GET("/api/v1/admin/question-packages/{id}", path(id))).data);
}

export async function createPackage(body: PackageBody) {
  return need((await api.POST("/api/v1/admin/question-packages", { body })).data);
}

export async function renamePackage(id: string, name: string) {
  const { data } = await api.PATCH("/api/v1/admin/question-packages/{id}", {
    ...path(id),
    body: { name },
  });
  return need(data);
}

export async function deletePackage(id: string) {
  await api.DELETE("/api/v1/admin/question-packages/{id}", path(id));
}

export async function copyPackage(id: string) {
  return need((await api.POST("/api/v1/admin/question-packages/{id}/copy", path(id))).data);
}

export async function listShareRecipients(id: string, query: { cursor?: string; limit: number }) {
  const { data } = await api.GET("/api/v1/admin/question-packages/{id}/share-recipients", {
    params: { path: { id }, query: { ...query, limit: String(query.limit) } },
  });
  return need(data);
}

/** Mengganti seluruh daftar berbagi. */
export async function setShares(id: string, shares: PackageShare[]) {
  const { data } = await api.PUT("/api/v1/admin/question-packages/{id}/shares", {
    ...path(id),
    body: { shares },
  });
  return need(data);
}

export async function listQuestions(
  id: string,
  query: { type?: string; missing_key?: string; cursor?: string; limit: number },
) {
  const { data } = await api.GET("/api/v1/admin/question-packages/{id}/questions", {
    params: { path: { id }, query: { ...query, limit: String(query.limit) } },
  });
  return need(data);
}

export async function getQuestion(id: string, questionId: string) {
  const { data } = await api.GET(
    "/api/v1/admin/question-packages/{id}/questions/{question_id}",
    questionPath(id, questionId),
  );
  return need(data);
}

export async function createQuestion(id: string, body: QuestionBody) {
  const { data } = await api.POST("/api/v1/admin/question-packages/{id}/questions", {
    ...path(id),
    body,
  });
  return need(data);
}

export async function updateQuestion(id: string, questionId: string, body: QuestionBody) {
  const { data } = await api.PUT("/api/v1/admin/question-packages/{id}/questions/{question_id}", {
    ...questionPath(id, questionId),
    body,
  });
  return need(data);
}

export async function deleteQuestion(id: string, questionId: string) {
  await api.DELETE(
    "/api/v1/admin/question-packages/{id}/questions/{question_id}",
    questionPath(id, questionId),
  );
}

/** Menitipkan soal ke job import; mengembalikan `job_id`. */
export async function importQuestions(id: string, body: BulkBody, key: string) {
  const { data } = await api.POST("/api/v1/admin/question-packages/{id}/questions/bulk", {
    params: { path: { id }, header: { "Idempotency-Key": key } },
    body,
  });
  return need(data).job_id;
}

export async function listPassages(packageId: string, query: { cursor?: string; limit: number }) {
  const { data } = await api.GET("/api/v1/admin/passages", {
    params: {
      query: { package_id: packageId, cursor: query.cursor, limit: String(query.limit) },
    },
  });
  return need(data);
}

export async function createPassage(packageId: string, body: PassageBody) {
  const { data } = await api.POST("/api/v1/admin/passages", {
    body: { package_id: packageId, ...body },
  });
  return need(data);
}

export async function updatePassage(id: string, body: PassageBody) {
  return need((await api.PUT("/api/v1/admin/passages/{id}", { ...path(id), body })).data);
}

export async function deletePassage(id: string) {
  await api.DELETE("/api/v1/admin/passages/{id}", path(id));
}

export async function uploadMedia(file: File) {
  const { data } = await api.POST("/api/v1/admin/media", {
    // Tipe OpenAPI berkas biner adalah string; isi sebenarnya disusun `bodySerializer`.
    body: { file: file.name },
    bodySerializer: () => {
      const form = new FormData();
      form.append("file", file);
      return form;
    },
  });
  return need(data);
}

export async function listSubjects() {
  return need((await api.GET("/api/v1/admin/subjects")).data).items;
}

export async function listExamTypes() {
  return need((await api.GET("/api/v1/admin/exam-types")).data).items;
}
