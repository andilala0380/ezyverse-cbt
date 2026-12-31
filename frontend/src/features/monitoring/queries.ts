// Data Live Monitoring (FE §7.3, §10.3): dimuat lewat REST lalu diperbarui event kanal staf ujian.
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { useCallback, useEffect, useMemo } from "react";

import { coalesced } from "@/shared/lib/coalesced";
import { examStaffTopic, useTopic, type ServerEvent } from "@/shared/lib/realtime";

import {
  getAnswers,
  getExamTitle,
  listParticipants,
  listPendingDevices,
  type DeviceRequest,
} from "./api";
import { applyEvent, toRoster, type Roster } from "./roster";

export const monitoringKeys = {
  roster: (exam: string) => ["monitoring", "roster", exam] as const,
  devices: (exam: string) => ["monitoring", "devices", exam] as const,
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

/** Permintaan perangkat yang menunggu. Dimuat ulang oleh {@link useRoster}, yang memegang topiknya. */
export function useDeviceRequests(exam: string, enabled: boolean) {
  const client = useQueryClient();
  const queryKey = monitoringKeys.devices(exam);
  const query = useQuery({
    queryKey,
    queryFn: () => listPendingDevices(exam),
    enabled,
    staleTime: 0,
  });
  /** Membuang yang sudah diputuskan tanpa menunggu server, lalu memuat ulang. */
  const settle = useCallback(
    (ids: readonly string[]) => {
      const key = monitoringKeys.devices(exam);
      client.setQueryData<DeviceRequest[]>(key, (rows) =>
        rows?.filter((row) => !ids.includes(row.id)),
      );
      void client.invalidateQueries({ queryKey: key });
    },
    [client, exam],
  );
  return { ...query, settle };
}

/** Banyak siswa bisa meminta izin bersamaan; daftarnya dimuat paling sering sekali per detik. */
const DEVICES_GAP_MS = 1_000;

/**
 * Daftar peserta `exam` yang mengikuti event. Hanya `load` yang memuatnya (`enabled: false`):
 * pemuatan otomatis React Query dapat menimpa event yang baru diterapkan dengan data lebih lama.
 */
export function useRoster(exam: string) {
  const client = useQueryClient();
  const queryKey = monitoringKeys.roster(exam);
  const queryFn = async () => toRoster(await listParticipants(exam));
  const query = useQuery({ queryKey, queryFn, enabled: false });

  const refreshDevices = useMemo(
    () =>
      coalesced(
        () => client.invalidateQueries({ queryKey: monitoringKeys.devices(exam) }),
        DEVICES_GAP_MS,
      ),
    [client, exam],
  );

  const load = useCallback(async () => {
    refreshDevices();
    const key = monitoringKeys.roster(exam);
    // Pemuatan yang dimulai sebelum langganan aktif bisa melewatkan event; diulang dari awal.
    await client.cancelQueries({ queryKey: key });
    return client.fetchQuery({
      queryKey: key,
      queryFn: async () => toRoster(await listParticipants(exam)),
      staleTime: 0,
    });
  }, [client, exam, refreshDevices]);

  // Tampil secepatnya, tanpa menunggu WebSocket tersambung. Galatnya ada di `query.error`.
  useEffect(() => {
    load().catch(() => undefined);
  }, [load]);

  const { disconnected, reload } = useTopic(examStaffTopic(exam), load, (event: ServerEvent) => {
    // Satu topik hanya punya satu pelanggan, jadi panel perangkat ikut dari sini.
    if (event.type === "device_event") {
      // Login yang ditolak (`account_in_use`) belum membuat permintaan (Q-157).
      if ((event.data as { kind?: unknown }).kind !== "account_in_use") refreshDevices();
      return undefined;
    }
    const current = client.getQueryData<Roster>(queryKey);
    if (!current) return "reload";
    const { roster, applied } = applyEvent(current, event);
    if (roster !== current) client.setQueryData(queryKey, roster);
    return applied;
  });

  return { ...query, load, reload, disconnected };
}
