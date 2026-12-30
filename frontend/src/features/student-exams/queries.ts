// Kunci query dan hook ujian siswa (FE §7.2; Q-133 a). Daftar dimuat ulang saat jendela fokus dan
// sekali tepat saat jendela ujian berikutnya dibuka atau ditutup; berkala hanya selama ada ujian yang
// diblokir.
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useCallback, useEffect, useState } from "react";

import { ApiError } from "@/shared/lib/api-client";
import { dropExamImages, openLocalExam, tidyLocalExams } from "@/shared/lib/offline";
import { serverNow, serverOffset, syncClock } from "@/shared/lib/server-clock";

import {
  getExamState,
  getPaper,
  listStudentExams,
  type Paper,
  startExam,
  type StudentExams,
  submitExam,
} from "./api";
import { isMissed, nextBoundary } from "./tabs";

/** Cadangan bila event `unblocked` tidak sampai, misalnya saat realtime terputus (Q-152 a). */
const BLOCKED_REFETCH_MS = 15_000;

export const studentExamKeys = {
  all: ["student-exams"] as const,
  list: ["student-exams", "list"] as const,
  paper: (id: string) => ["student-exams", "paper", id] as const,
  state: (id: string) => ["student-exams", "state", id] as const,
  local: (participant: string) => ["student-exams", "local", participant] as const,
};

/** Menandai daftar usang saat status berubah di halaman pengerjaan; daftar dianggap segar 30 detik. */
export function useRefreshExamList(): () => void {
  const client = useQueryClient();
  return useCallback(
    () => void client.invalidateQueries({ queryKey: studentExamKeys.list }),
    [client],
  );
}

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
    refetchInterval: ({ state }) =>
      state.data?.items.some((exam) => exam.status === "diblokir") ? BLOCKED_REFETCH_MS : false,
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

/**
 * Menghapus data ujian yang sudah berakhir dari perangkat ini setelah daftar dimuat (Q-150). Hasilnya
 * ID ujian yang submit-nya masih menunggu dan masih dapat dikirim.
 */
export function useTidyLocalExams(list: ReturnType<typeof useStudentExams>): string | null {
  const [queued, setQueued] = useState<string | null>(null);
  const { data } = list;
  useEffect(() => {
    if (!data) return;
    let open = true;
    const find = (id: string) => data.items.find((exam) => exam.id === id);
    const isOver = (id: string) => {
      const exam = find(id);
      return !exam || exam.status === "selesai" || isMissed(exam, serverNow(data.offset));
    };
    // Status selain ini berarti gambarnya tidak dibutuhkan lagi, juga milik siswa lain di komputer ini.
    const working = data.items.some(({ status }) => ["berlangsung", "diblokir"].includes(status));
    if (!working) void dropExamImages();
    void tidyLocalExams(isOver).then((waiting) => {
      if (!open) return;
      setQueued(waiting.find((id) => find(id)?.status === "berlangsung") ?? null);
    });
    return () => {
      open = false;
    };
  }, [data]);
  return queued;
}

export function useStartExam(id: string) {
  const client = useQueryClient();
  return useMutation({
    mutationFn: (token: string) => startExam(id, token),
    onSuccess: () => client.invalidateQueries({ queryKey: studentExamKeys.all }),
  });
}

/** Paper dan state halaman pengerjaan; selalu diambil baru dan tidak disimpan setelah ditinggalkan. */
export function usePaper(id: string) {
  return useQuery({
    queryKey: studentExamKeys.paper(id),
    queryFn: () => getPaper(id),
    staleTime: Infinity,
    gcTime: 0,
    retry: retryTransient,
  });
}

/** Data peserta ini di perangkat (FE §11.3); `null` bila perangkat tidak dapat menyimpan. */
export function useLocalExam(paper: Paper | undefined) {
  return useQuery({
    queryKey: studentExamKeys.local(paper?.participant_id ?? ""),
    queryFn: () => (paper ? openLocalExam(paper.participant_id, paper.exam_id) : null),
    enabled: paper !== undefined,
    staleTime: Infinity,
    gcTime: 0,
    networkMode: "always",
  });
}

/** Dimuat ulang saat jendela fokus dan koneksi pulih (Q-149), agar tenggat dan status terbaru. */
export function useExamState(id: string) {
  return useQuery({
    queryKey: studentExamKeys.state(id),
    queryFn: async () => {
      const data = await getExamState(id);
      return { ...data, clock: syncClock(data.server_now) };
    },
    staleTime: 0,
    gcTime: 0,
    // Saat offline permintaan gagal, bukan menggantung, sehingga waktu habis tetap diproses.
    networkMode: "always",
    refetchOnWindowFocus: "always",
    refetchOnReconnect: "always",
    retry: retryTransient,
  });
}

/** Galat dengan arti tetap tidak diulang; gangguan jaringan dan server diulang dua kali. */
function retryTransient(failures: number, error: Error): boolean {
  return failures < 2 && !(error instanceof ApiError && error.status < 500);
}

export function useSubmitExam(id: string) {
  const client = useQueryClient();
  return useMutation({
    mutationFn: (key: string) => submitExam(id, key),
    networkMode: "always",
    onSuccess: (done) => {
      // Halaman hasil membaca daftar; isinya langsung diperbarui, lalu dimuat ulang.
      client.setQueryData<StudentExams>(
        studentExamKeys.list,
        (list) =>
          list && {
            ...list,
            items: list.items.map((exam) =>
              exam.id === id
                ? { ...exam, status: done.status, final_score: done.final_score ?? null }
                : exam,
            ),
          },
      );
      void client.invalidateQueries({ queryKey: studentExamKeys.list });
    },
  });
}
