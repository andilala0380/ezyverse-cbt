// Permintaan perangkat siswa (PRD PRC-09, AUTH-04..06; Q-158): pencarian, dan batas 15 menit.
import { z } from "zod";

import { REASON_MAX } from "./actions";
import type { DeviceRequest } from "./api";

export const DEVICES_PERM = "devices:decide";

/** Menunggu lebih lama dari ini dilewati *Pilih Semua* dan setujui massal, seperti di server. */
export const STALE_MS = 15 * 60_000;

export function isStale({ requested_at }: DeviceRequest, now: number): boolean {
  return now - Date.parse(requested_at) > STALE_MS;
}

export function searchRequests(
  requests: readonly DeviceRequest[],
  text: string,
): readonly DeviceRequest[] {
  const needle = text.trim().toLowerCase();
  if (needle === "") return requests;
  return requests.filter((row) =>
    [row.student_name, row.nisn, row.class_name, row.device_label].some((value) =>
      value?.toLowerCase().includes(needle),
    ),
  );
}

export const rejectSchema = z.object({
  reason: z
    .string()
    .trim()
    .refine((text) => [...text].length <= REASON_MAX, "invalid"),
});
