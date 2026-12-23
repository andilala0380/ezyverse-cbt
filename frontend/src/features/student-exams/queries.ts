// Kunci query dan hook ujian siswa (FE §7.2; Q-133 a). Daftar dimuat ulang saat jendela fokus dan
// sekali tepat saat jendela ujian berikutnya dibuka atau ditutup; tanpa polling berkala.
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useEffect } from "react";

import { serverNow, serverOffset } from "@/shared/lib/server-clock";

import { listStudentExams, startExam } from "./api";
import { nextBoundary } from "./tabs";

export const studentExamKeys = {
  all: ["student-exams"] as const,
  list: ["student-exams", "list"] as const,
};

/** Batas setTimeout browser (~24,8 hari); jendela lebih jauh ditangani fokus berikutnya. */
const MAX_TIMEOUT = 2_147_483_647;

export function useStudentExams() {
  const query = useQuery({
    queryKey: studentExamKeys.list,
    queryFn: async () => {
      const data = await listStudentExams();
      return { ...data, offset: serverOffset(data.server_now) };
    },
    refetchOnWindowFocus: true,
  });
  const { data, refetch } = query;
  useEffect(() => {
    if (!data) return;
    const now = serverNow(data.offset);
    const next = nextBoundary(data.items, now);
    if (next === null) return;
    const timer = setTimeout(() => void refetch(), Math.min(next - now + 1_000, MAX_TIMEOUT));
    return () => clearTimeout(timer);
  }, [data, refetch]);
  return query;
}

export function useStartExam(id: string) {
  const client = useQueryClient();
  return useMutation({
    mutationFn: (token: string) => startExam(id, token),
    onSuccess: () => client.invalidateQueries({ queryKey: studentExamKeys.all }),
  });
}
