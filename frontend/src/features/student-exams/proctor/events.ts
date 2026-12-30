// Event pengawas untuk siswa (PRD 7.3; ADR-0028 s.d. ADR-0031): bentuk datanya diperiksa di satu tempat.
import type { ServerEvent } from "@/shared/lib/realtime";

export type ProctorWarning = { id: string; message: string; sent_at: string };

export type ProctorEvent =
  | { type: "proctor_warning"; examId: string; warning: ProctorWarning }
  | { type: "time_extension"; examId: string; minutes: number; reason: string }
  | { type: "force_submitted" | "unblocked" | "reopened"; examId: string };

/** `null` untuk event lain atau data yang tidak dikenali. */
export function proctorEvent({ type, data }: ServerEvent): ProctorEvent | null {
  if (typeof data !== "object" || data === null) return null;
  const {
    exam_id: examId,
    id,
    message,
    sent_at,
    minutes,
    reason,
  } = data as Record<string, unknown>;
  if (typeof examId !== "string") return null;
  switch (type) {
    case "proctor_warning":
      return typeof id === "string" && typeof message === "string" && typeof sent_at === "string"
        ? { type, examId, warning: { id, message, sent_at } }
        : null;
    case "time_extension":
      return typeof minutes === "number"
        ? { type, examId, minutes, reason: typeof reason === "string" ? reason : "" }
        : null;
    case "force_submitted":
    case "unblocked":
    case "reopened":
      return { type, examId };
    default:
      return null;
  }
}
