// Kunci query fitur ujian (FE §7.3).
import { keepPreviousData, useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { collectAll, MAX_LIMIT, type PageSize } from "@/shared/lib/cursor";

import {
  createExam,
  deleteExam,
  getExam,
  listAllPackages,
  listClasses,
  listExams,
  listExamTypes,
  listSessionSlots,
  listSubjects,
  updateExam,
  type ExamBody,
  type UpdateExamBody,
} from "./api";

export const examKeys = {
  all: ["exams"] as const,
  list: (params: { pageSize: PageSize; cursor?: string }) => ["exams", "list", params] as const,
  detail: (id: string) => ["exams", "detail", id] as const,
  options: (kind: string) => ["exams", "options", kind] as const,
};

export function useExams(params: { pageSize: PageSize; cursor?: string }) {
  return useQuery({
    queryKey: examKeys.list(params),
    queryFn: async () => {
      if (params.pageSize === "all") {
        const items = await collectAll((cursor) => listExams({ cursor, limit: MAX_LIMIT }));
        return { items, next_cursor: null };
      }
      return listExams({ cursor: params.cursor, limit: params.pageSize });
    },
    placeholderData: keepPreviousData,
  });
}

export function useExam(id: string | undefined) {
  return useQuery({
    queryKey: examKeys.detail(id ?? ""),
    queryFn: () => getExam(id ?? ""),
    enabled: id !== undefined,
  });
}

const OPTION_STALE = 60_000;

/** Daftar pilihan form ujian; mapel dan jenis ujian juga dipakai kolom daftar ujian. */
export function useExamOptions() {
  const subjects = useQuery({
    queryKey: examKeys.options("subjects"),
    queryFn: listSubjects,
    staleTime: OPTION_STALE,
  });
  const examTypes = useQuery({
    queryKey: examKeys.options("exam_types"),
    queryFn: listExamTypes,
    staleTime: OPTION_STALE,
  });
  return { subjects, examTypes };
}

export function useScheduleOptions() {
  const sessionSlots = useQuery({
    queryKey: examKeys.options("session_slots"),
    queryFn: listSessionSlots,
    staleTime: OPTION_STALE,
  });
  const classes = useQuery({
    queryKey: examKeys.options("classes"),
    queryFn: listClasses,
    staleTime: OPTION_STALE,
  });
  return { sessionSlots, classes };
}

export function usePackages() {
  return useQuery({
    queryKey: examKeys.options("packages"),
    queryFn: listAllPackages,
    staleTime: OPTION_STALE,
  });
}

export function useSaveExam(id: string | undefined) {
  const client = useQueryClient();
  return useMutation({
    mutationFn: (body: UpdateExamBody) =>
      id === undefined ? createExam(body as ExamBody) : updateExam(id, body),
    onSuccess: (exam) => client.setQueryData(examKeys.detail(exam.id), exam),
    onSettled: () => client.invalidateQueries({ queryKey: ["exams", "list"] }),
  });
}

export function useDeleteExam() {
  const client = useQueryClient();
  return useMutation({
    mutationFn: (id: string) => deleteExam(id),
    onSettled: () => client.invalidateQueries({ queryKey: ["exams", "list"] }),
  });
}
