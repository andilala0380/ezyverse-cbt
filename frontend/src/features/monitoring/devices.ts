// Permintaan perangkat siswa (PRD PRC-09, AUTH-04..06; Q-158): pencarian, batas 15 menit, dan jeda
// pemuatan ulang.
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

/**
 * `run` paling sering sekali per `gap` dan tidak pernah tumpang tindih. Permintaan yang datang saat
 * `run` berjalan memicu satu `run` lagi sesudahnya, sehingga perubahan terakhir tidak terlewat.
 */
export function coalesced(run: () => Promise<unknown>, gap: number): () => void {
  let busy = false;
  let wanted = false;
  const start = () => {
    wanted = busy;
    if (busy) return;
    busy = true;
    const rest = new Promise((resolve) => setTimeout(resolve, gap));
    void Promise.allSettled([run(), rest]).then(() => {
      busy = false;
      if (wanted) start();
    });
  };
  return start;
}
