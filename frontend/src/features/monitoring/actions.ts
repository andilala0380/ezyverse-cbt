// Aksi pengawas per peserta (PRD PRC-03..08): izin yang dibutuhkan dan status yang membolehkannya.
// Hanya menentukan yang ditampilkan; server tetap memeriksa keduanya (ADR-0028..0031).
import { z } from "zod";

import type { Participant } from "./api";
import type { Status } from "./roster";

export const ACTIONS = [
  "warn",
  "extend_time",
  "unblock",
  "reopen",
  "force_submit",
  "kick",
] as const;
export type Action = (typeof ACTIONS)[number];

const RUNNING: readonly Status[] = ["berlangsung", "diblokir"];

const RULES: Record<Action, { permission: string; statuses: readonly Status[] }> = {
  warn: { permission: "participants:warn", statuses: RUNNING },
  extend_time: {
    permission: "participants:extend_time",
    statuses: ["terjadwal", "sudah_login", ...RUNNING],
  },
  unblock: { permission: "participants:unblock", statuses: ["diblokir"] },
  reopen: { permission: "participants:reopen", statuses: ["selesai"] },
  force_submit: { permission: "participants:force_submit", statuses: RUNNING },
  kick: { permission: "participants:kick", statuses: RUNNING },
};

export function permitted(permissions: ReadonlySet<string> | null): readonly Action[] {
  return ACTIONS.filter((action) => permissions?.has(RULES[action].permission) ?? false);
}

/** Yang berlaku untuk peserta ini. Siswa yang belum pernah mulai belum punya ID peserta. */
export function applicable(
  allowed: readonly Action[],
  { participant_id: id, status }: Participant,
): Action[] {
  if (!id) return [];
  return allowed.filter((action) => RULES[action].statuses.includes(status as Status));
}

/** Batas server (ADR-0028, ADR-0029). */
export const MESSAGE_MAX = 300;
export const REASON_MAX = 200;
export const MINUTES_MAX = 120;
/** Tombol bantu; menit lain diketik (PRD PRC-04, PRC-06). */
export const MINUTE_PRESETS = [5, 10, 15, 30] as const;

/** Server menghitung karakter, bukan satuan UTF-16. */
const atMost = (max: number) => (text: string) => [...text].length <= max;

const minutes = (min: number) =>
  z
    .string()
    .trim()
    .min(1, "required")
    .refine((text) => /^\d+$/.test(text) && Number(text) >= min && Number(text) <= MINUTES_MAX, {
      message: "invalid",
    });

export const warnSchema = z.object({
  message: z.string().trim().min(1, "required").refine(atMost(MESSAGE_MAX), "invalid"),
});
export const extendSchema = z.object({
  minutes: minutes(1),
  reason: z.string().trim().refine(atMost(REASON_MAX), "invalid"),
});
export const reopenSchema = z.object({ minutes: minutes(0) });
