// Data Live Monitoring (FE §7.3, §10.3): dimuat lewat REST lalu diperbarui event kanal staf ujian.
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { useCallback, useEffect } from "react";

import { examStaffTopic, useTopic, type ServerEvent } from "@/shared/lib/realtime";

import { getAnswers, getExamTitle, listParticipants } from "./api";
import { applyEvent, toRoster, type Roster } from "./roster";

export const monitoringKeys = {
  roster: (exam: string) => ["monitoring", "roster", exam] as const,
  title: (exam: string) => ["monitoring", "title", exam] as const,
  answers: (exam: string, participant: string) =>
    ["monitoring", "answers", exam, participant] as const,
};

export function useExamTitle(exam: string) {
  return useQuery({ queryKey: monitoringKeys.title(exam), queryFn: () => getExamTitle(exam) });
}

/**
 * Jawaban seorang peserta saat dialognya dibuka. Tidak dimuat ulang sendiri, agar soal yang sedang
 * dibaca tidak bergeser, dan tidak disimpan setelah dialog ditutup.
 */
export function useAnswers(exam: string, participant: string) {
  return useQuery({
    queryKey: monitoringKeys.answers(exam, participant),
    queryFn: () => getAnswers(exam, participant),
    gcTime: 0,
    refetchOnWindowFocus: false,
    refetchOnReconnect: false,
  });
}

/**
 * Daftar peserta `exam` yang mengikuti event. Hanya `load` yang memuatnya (`enabled: false`):
 * pemuatan otomatis React Query dapat menimpa event yang baru diterapkan dengan data lebih lama.
 */
export function useRoster(exam: string) {
  const client = useQueryClient();
  const queryKey = monitoringKeys.roster(exam);
  const queryFn = async () => toRoster(await listParticipants(exam));
  const query = useQuery({ queryKey, queryFn, enabled: false });

  const load = useCallback(async () => {
    const key = monitoringKeys.roster(exam);
    // Pemuatan yang dimulai sebelum langganan aktif bisa melewatkan event; diulang dari awal.
    await client.cancelQueries({ queryKey: key });
    return client.fetchQuery({
      queryKey: key,
      queryFn: async () => toRoster(await listParticipants(exam)),
      staleTime: 0,
    });
  }, [client, exam]);

  // Tampil secepatnya, tanpa menunggu WebSocket tersambung. Galatnya ada di `query.error`.
  useEffect(() => {
    load().catch(() => undefined);
  }, [load]);

  const { disconnected, reload } = useTopic(examStaffTopic(exam), load, (event: ServerEvent) => {
    const current = client.getQueryData<Roster>(queryKey);
    if (!current) return "reload";
    const { roster, applied } = applyEvent(current, event);
    if (roster !== current) client.setQueryData(queryKey, roster);
    return applied;
  });

  return { ...query, load, reload, disconnected };
}
