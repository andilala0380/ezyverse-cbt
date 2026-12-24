// Skema form penugasan (Q-096, Q-140 a). Cakupan memilih jenis lalu rujukannya; keberadaan rujukan
// dan prasyarat ruang/sesi (PRD 3.4) diperiksa server. Waktu dari input `datetime-local` (zona
// browser) dikirim sebagai RFC 3339; urutan dan batasan diperiksa server.
import { z } from "zod";

import type { AssignBody } from "./api";

/** Jenis cakupan PRD 3.3, urutan pemilih. */
export const SCOPE_TYPES = [
  "tenant",
  "exam",
  "exam_session",
  "exam_room",
  "class",
  "subject",
] as const;

export type ScopeType = (typeof SCOPE_TYPES)[number];

export function isScopeType(value: string): value is ScopeType {
  return (SCOPE_TYPES as readonly string[]).includes(value);
}

export const SCOPE_REF_FIELDS = [
  "exam_id",
  "session_slot_id",
  "room_id",
  "class_id",
  "subject_id",
] as const;

export type ScopeRefField = (typeof SCOPE_REF_FIELDS)[number];

/** Rujukan yang wajib untuk setiap jenis cakupan (BE §9.3, Q-140). */
export const SCOPE_REFS: Record<ScopeType, readonly ScopeRefField[]> = {
  tenant: [],
  exam: ["exam_id"],
  exam_session: ["exam_id", "session_slot_id"],
  exam_room: ["exam_id", "room_id"],
  class: ["class_id"],
  subject: ["subject_id"],
};

export const assignSchema = z
  .object({
    user_id: z.string().min(1, "required"),
    role_id: z.string().min(1, "required"),
    scope_type: z.enum(SCOPE_TYPES),
    exam_id: z.string(),
    session_slot_id: z.string(),
    room_id: z.string(),
    class_id: z.string(),
    subject_id: z.string(),
    valid_from: z.string(),
    valid_until: z.string(),
  })
  .superRefine((values, ctx) => {
    for (const field of SCOPE_REFS[values.scope_type]) {
      if (!values[field]) ctx.addIssue({ code: "custom", path: [field], message: "required" });
    }
  });

export type AssignValues = z.infer<typeof assignSchema>;

export const EMPTY_ASSIGN: AssignValues = {
  user_id: "",
  role_id: "",
  scope_type: "tenant",
  exam_id: "",
  session_slot_id: "",
  room_id: "",
  class_id: "",
  subject_id: "",
  valid_from: "",
  valid_until: "",
};

/** `scope` body `POST /admin/access/assignments`: hanya rujukan yang dipakai jenisnya. */
export function scopeBody(values: AssignValues): AssignBody["scope"] {
  const scope: NonNullable<AssignBody["scope"]> = { type: values.scope_type };
  for (const field of SCOPE_REFS[values.scope_type]) scope[field] = values[field];
  return scope;
}

/** Nama field server (`scope.exam_id`) ke field form (`exam_id`). */
export function formField(serverField: string): string {
  return serverField.startsWith("scope.") ? serverField.slice("scope.".length) : serverField;
}

/** Nilai `datetime-local` ke RFC 3339; kosong = `null` (bawaan server). */
export function toRfc3339(local: string): string | null {
  if (!local) return null;
  const time = new Date(local);
  return Number.isNaN(time.getTime()) ? null : time.toISOString();
}
