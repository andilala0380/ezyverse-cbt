// Form siswa (PRD MST-01, MST-05; Q-114): nilai form, aturan zod, dan konversi ke body API.
// Keunikan, agama tenant, dan rujukan master diperiksa server (`validation_failed`).
import { z } from "zod";

import type { CreateStudentBody, Student, UpdateStudentBody } from "./api";

const required = z.string().trim().min(1, "required");
const optional = z.string().trim();

export const studentSchema = z.object({
  username: required.regex(/^[A-Za-z0-9._-]{3,50}$/, "invalid"),
  name: required.max(100, "invalid"),
  nisn: optional.regex(/^(\d{10})?$/, "invalid"),
  class_id: required,
  /** ID dari master, atau teks yang diketik untuk sesi/ruang baru. */
  session_slot_id: optional,
  room_id: optional,
  religion: optional,
  /** Hanya saat membuat; kosong = dibuat server. */
  password: z.string().refine((text) => text === "" || (text.length >= 6 && text.length <= 64), {
    message: "invalid",
  }),
});

export type StudentFormValues = z.infer<typeof studentSchema>;
export const STUDENT_FIELDS = Object.keys(studentSchema.shape) as (keyof StudentFormValues)[];

export function studentValues(student: Student | null): StudentFormValues {
  return {
    username: student?.username ?? "",
    name: student?.name ?? "",
    nisn: student?.nisn ?? "",
    class_id: student?.class_id ?? "",
    session_slot_id: student?.session_slot_id ?? "",
    room_id: student?.room_id ?? "",
    religion: student?.religion ?? "",
    password: "",
  };
}

const orNull = (text: string) => text || null;

export function createBody(values: StudentFormValues): CreateStudentBody {
  return {
    username: values.username,
    name: values.name,
    nisn: orNull(values.nisn),
    class_id: values.class_id,
    session_slot_id: orNull(values.session_slot_id),
    room_id: orNull(values.room_id),
    religion: orNull(values.religion),
    password: orNull(values.password),
  };
}

/**
 * Hanya field yang berubah: rujukan ke master yang sudah dihapus ditolak server bila dikirim
 * ulang, padahal siswa boleh tetap memakainya (MST-05).
 */
export function updateBody(student: Student, values: StudentFormValues): UpdateStudentBody {
  const before = studentValues(student);
  const body: UpdateStudentBody = {};
  if (values.username !== before.username) body.username = values.username;
  if (values.name !== before.name) body.name = values.name;
  if (values.class_id !== before.class_id) body.class_id = values.class_id;
  for (const field of ["nisn", "session_slot_id", "room_id", "religion"] as const) {
    if (values[field] !== before[field]) body[field] = orNull(values[field]);
  }
  return body;
}
