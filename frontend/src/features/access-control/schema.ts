// Skema form penugasan (Q-096, Q-108 a): cakupan baru hanya `tenant`. Waktu dari input
// `datetime-local` (zona browser) dikirim sebagai RFC 3339; urutan dan batasan diperiksa server.
import { z } from "zod";

export const assignSchema = z.object({
  user_id: z.string().min(1, "required"),
  role_id: z.string().min(1, "required"),
  valid_from: z.string(),
  valid_until: z.string(),
});

export type AssignValues = z.infer<typeof assignSchema>;

/** Nilai `datetime-local` ke RFC 3339; kosong = `null` (bawaan server). */
export function toRfc3339(local: string): string | null {
  if (!local) return null;
  const time = new Date(local);
  return Number.isNaN(time.getTime()) ? null : time.toISOString();
}
