// Pembagian tab dan tombol kartu ujian siswa (PRD STU-01; Q-133 a), dihitung dari `status`, jendela
// sesi, dan waktu server (FE §11.2). Fungsi murni agar dapat diuji tanpa DOM.
import type { StudentExam } from "./api";

export const TABS = ["available", "ongoing", "finished", "all"] as const;
export type Tab = (typeof TABS)[number];

/** Tombol kartu: mulai (jendela terbuka), belum dibuka, lanjutkan, atau tanpa tombol. */
export type Action = "start" | "not_open" | "resume" | "none";

/** Lencana tambahan di luar status: terlewat = `terjadwal` dan jendela sudah tutup. */
export function isMissed(exam: StudentExam, now: number): boolean {
  return exam.status === "terjadwal" && Date.parse(exam.ends_at) <= now;
}

/** Tab utama ujian; setiap ujian juga ada di tab *Semua*. `null` = hanya di *Semua* (terlewat). */
export function tabOf(exam: StudentExam, now: number): Exclude<Tab, "all"> | null {
  switch (exam.status) {
    case "terjadwal":
      return isMissed(exam, now) ? null : "available";
    case "berlangsung":
    case "diblokir":
      return "ongoing";
    case "selesai":
      return "finished";
    default:
      return null;
  }
}

export function inTab(exam: StudentExam, tab: Tab, now: number): boolean {
  return tab === "all" || tabOf(exam, now) === tab;
}

export function actionOf(exam: StudentExam, now: number): Action {
  if (exam.status === "berlangsung") return "resume";
  if (exam.status !== "terjadwal" || isMissed(exam, now)) return "none";
  return Date.parse(exam.starts_at) <= now ? "start" : "not_open";
}

/** Waktu buka atau tutup jendela terdekat setelah `now`, untuk memuat ulang daftar tepat waktu. */
export function nextBoundary(exams: StudentExam[], now: number): number | null {
  let next: number | null = null;
  for (const exam of exams) {
    for (const at of [Date.parse(exam.starts_at), Date.parse(exam.ends_at)]) {
      if (at > now && (next === null || at < next)) next = at;
    }
  }
  return next;
}
