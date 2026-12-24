// Form ujian (PRD EXM-01..08; Q-139 opsi a): nilai form, aturan zod, dan konversi ke body API.
// Aturan isi yang bergantung pada data lain (paket cocok dengan mapel, agama di daftar tenant,
// sesi dan kelas yang ada) diperiksa server (`validation_failed`).
import { z } from "zod";

import { fromZonedInput, toZonedInput } from "@/shared/lib/datetime";

import type { Exam, UpdateExamBody } from "./api";

export const TITLE_MAX = 200;
export const DURATION_MAX = 1440;
export const KKM_MAX = 100;

const required = z.string().trim().min(1, "required");
const wholeNumber = (min: number, max: number) =>
  required.refine((text) => /^\d+$/.test(text) && Number(text) >= min && Number(text) <= max, {
    message: "invalid",
  });

const windowSchema = z
  .object({ session_slot_id: required, starts_at: required, ends_at: required })
  .refine((window) => window.ends_at > window.starts_at, {
    message: "invalid",
    path: ["ends_at"],
  });

export const examSchema = z
  .object({
    title: required.max(TITLE_MAX, "invalid"),
    subject_id: required,
    exam_type_id: required,
    package_id: required,
    duration_minutes: wholeNumber(1, DURATION_MAX),
    kkm: wholeNumber(0, KKM_MAX),
    shuffle_questions: z.boolean(),
    shuffle_options: z.boolean(),
    show_score: z.boolean(),
    show_token: z.boolean(),
    session_windows: z.array(windowSchema),
    class_ids: z.array(z.string()),
    religion_mode: z.enum(["all", "specific"]),
    religion: z.string(),
    late_cut: z.boolean(),
    regenerate_token: z.boolean(),
  })
  .superRefine((values, ctx) => {
    const seen = new Set<string>();
    values.session_windows.forEach((window, index) => {
      if (!window.session_slot_id) return;
      if (seen.has(window.session_slot_id)) {
        ctx.addIssue({
          code: "custom",
          message: "duplicate",
          path: ["session_windows", index, "session_slot_id"],
        });
      }
      seen.add(window.session_slot_id);
    });
    if (values.religion_mode === "specific" && !values.religion.trim()) {
      ctx.addIssue({ code: "custom", message: "required", path: ["religion"] });
    }
  });

export type ExamFormValues = z.infer<typeof examSchema>;

export const EMPTY_EXAM: ExamFormValues = {
  title: "",
  subject_id: "",
  exam_type_id: "",
  package_id: "",
  duration_minutes: "",
  kkm: "",
  shuffle_questions: false,
  shuffle_options: false,
  show_score: false,
  show_token: true,
  session_windows: [],
  class_ids: [],
  religion_mode: "all",
  religion: "",
  late_cut: false,
  regenerate_token: false,
};

export function formValues(exam: Exam, timeZone: string | undefined): ExamFormValues {
  return {
    title: exam.title,
    subject_id: exam.subject_id,
    exam_type_id: exam.exam_type_id,
    package_id: exam.package_id,
    duration_minutes: String(exam.duration_minutes),
    kkm: String(exam.kkm),
    shuffle_questions: exam.shuffle_questions,
    shuffle_options: exam.shuffle_options,
    show_score: exam.show_score,
    show_token: !exam.hide_token,
    session_windows: exam.session_windows.map((window) => ({
      session_slot_id: window.session_slot_id,
      starts_at: toZonedInput(window.starts_at, timeZone),
      ends_at: toZonedInput(window.ends_at, timeZone),
    })),
    class_ids: [...exam.class_ids],
    religion_mode: exam.religion_filter ? "specific" : "all",
    religion: exam.religion_filter ?? "",
    late_cut: exam.late_cut,
    regenerate_token: false,
  };
}

/** Body `POST` (tanpa `regenerate_token`) atau `PUT` dari nilai form yang sudah lolos skema. */
export function examBody(
  values: ExamFormValues,
  timeZone: string | undefined,
  editing: boolean,
): UpdateExamBody {
  const body: UpdateExamBody = {
    title: values.title.trim(),
    subject_id: values.subject_id,
    exam_type_id: values.exam_type_id,
    package_id: values.package_id,
    duration_minutes: Number(values.duration_minutes),
    kkm: Number(values.kkm),
    shuffle_questions: values.shuffle_questions,
    shuffle_options: values.shuffle_options,
    show_score: values.show_score,
    hide_token: !values.show_token,
    session_windows: values.session_windows.map((window) => ({
      session_slot_id: window.session_slot_id,
      starts_at: fromZonedInput(window.starts_at, timeZone),
      ends_at: fromZonedInput(window.ends_at, timeZone),
    })),
    class_ids: values.class_ids,
    religion_filter: values.religion_mode === "specific" ? values.religion.trim() : null,
    late_cut: values.late_cut,
  };
  if (editing) body.regenerate_token = values.regenerate_token;
  return body;
}

/** Nama field galat server (`session_windows[1].ends_at`) menjadi jalur field form. */
export function formPath(serverField: string): string {
  if (serverField === "hide_token") return "show_token";
  if (serverField === "religion_filter") return "religion";
  if (/^class_ids\[\d+\]$/.test(serverField)) return "class_ids";
  return serverField.replace(/\[(\d+)\]/g, ".$1");
}

/** Field per tab, untuk menandai tab yang berisi galat. */
export const INFO_FIELDS = [
  "title",
  "subject_id",
  "exam_type_id",
  "package_id",
  "duration_minutes",
  "kkm",
  "shuffle_questions",
  "shuffle_options",
  "show_score",
  "show_token",
] as const;

const TOP_FIELDS = new Set<string>(Object.keys(EMPTY_EXAM));

/** Jalur field form yang memang ada; galat server untuk field lain ditampilkan sebagai pesan umum. */
export function isFormPath(path: string): boolean {
  return (
    TOP_FIELDS.has(path) || /^session_windows\.\d+\.(session_slot_id|starts_at|ends_at)$/.test(path)
  );
}

export type ExamTab = "info" | "schedule";
export const INFO_TAB: ExamTab = "info";
export const SCHEDULE_TAB: ExamTab = "schedule";
export const EXAM_TABS: readonly ExamTab[] = [INFO_TAB, SCHEDULE_TAB];

/** Tab tempat sebuah field berada. */
export function tabOf(path: string): ExamTab {
  const top = path.split(".")[0] ?? "";
  return (INFO_FIELDS as readonly string[]).includes(top) ? "info" : "schedule";
}
