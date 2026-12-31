// Kunci query fitur Laporan Pelanggaran (FE §7.3).
import { keepPreviousData, useQuery } from "@tanstack/react-query";

import { ACCOUNT_MAX_LIMIT, collectAll, MAX_LIMIT, type PageSize } from "@/shared/lib/cursor";

import { getExamTitle, listClasses, listEntries, listStudents, type ReportFilter } from "./api";

type ListParams = { filter: ReportFilter; pageSize: PageSize; cursor?: string };

export const violationKeys = {
  title: (exam: string) => ["violations", "title", exam] as const,
  list: (exam: string, params: ListParams) => ["violations", "list", exam, params] as const,
  classes: ["violations", "classes"] as const,
  students: (classId: string | null) => ["violations", "students", classId] as const,
};

const OPTION_STALE = 60_000;

export function useExamTitle(exam: string) {
  return useQuery({ queryKey: violationKeys.title(exam), queryFn: () => getExamTitle(exam) });
}

export function useEntries(exam: string, params: ListParams) {
  const { filter, pageSize, cursor } = params;
  return useQuery({
    queryKey: violationKeys.list(exam, params),
    queryFn: async () => {
      if (pageSize === "all") {
        const items = await collectAll((next) =>
          listEntries(exam, { ...filter, cursor: next, limit: MAX_LIMIT }),
        );
        return { items, next_cursor: null };
      }
      return listEntries(exam, { ...filter, cursor, limit: pageSize });
    },
    placeholderData: keepPreviousData,
  });
}

export function useClasses() {
  return useQuery({
    queryKey: violationKeys.classes,
    queryFn: listClasses,
    staleTime: OPTION_STALE,
  });
}

/** Siswa satu kelas; kosong selama kelasnya belum dipilih. */
export function useClassStudents(classId: string | null) {
  return useQuery({
    queryKey: violationKeys.students(classId),
    queryFn: () =>
      collectAll((cursor) =>
        listStudents({ class_id: classId ?? "", cursor, limit: ACCOUNT_MAX_LIMIT }),
      ),
    enabled: classId !== null,
    staleTime: OPTION_STALE,
  });
}
