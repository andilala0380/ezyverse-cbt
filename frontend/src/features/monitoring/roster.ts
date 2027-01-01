// Daftar peserta Live Monitoring di browser (PRD PRC-01, 7.3; ADR-0024..0026): menerapkan event ke
// daftar yang sudah dimuat, menyaringnya, dan menghitung kartu ringkasan dari daftar yang sama.
import type { ServerEvent } from "@/shared/lib/realtime";
import { syncClock, type ServerClock } from "@/shared/lib/server-clock";
import type { Applied } from "@/shared/lib/topic-sync";

import type { Participant, ParticipantsResponse } from "./api";

export type Roster = {
  participants: Participant[];
  strikeLimit: number;
  /** Preset pesan teguran sekolah (Q-165). */
  warningPresets: string[];
  /** `false`: siswa yang belum mulai tampil `terjadwal` karena presence tidak diketahui. */
  presenceAvailable: boolean;
  /** `false`: pengawas ini hanya mencakup sebagian sesi atau ruang (ADR-0036). */
  wholeExam: boolean;
  clock: ServerClock;
};

export function toRoster(response: ParticipantsResponse): Roster {
  return {
    participants: response.participants,
    strikeLimit: response.strike_limit,
    warningPresets: response.warning_presets,
    presenceAvailable: response.presence_available,
    wholeExam: response.whole_exam,
    clock: syncClock(response.server_now),
  };
}

/** Urutan kartu setelah *Total Peserta*. */
export const STATUSES = ["terjadwal", "sudah_login", "berlangsung", "diblokir", "selesai"] as const;
export type Status = (typeof STATUSES)[number];

const isRunning = (status: string) => status === "berlangsung" || status === "diblokir";

type Fields = Record<string, unknown>;

/** Perubahan satu siswa. `student` dicocokkan karena siswa yang belum mulai tanpa `participant_id`. */
type Change = { student: unknown; patch: Partial<Participant> };

function count(value: unknown): number | undefined {
  return typeof value === "number" ? value : undefined;
}

/** Hanya isian yang ada, agar event yang tidak lengkap tidak menghapus data. */
function defined(patch: Partial<Participant>): Partial<Participant> {
  return Object.fromEntries(Object.entries(patch).filter(([, value]) => value !== undefined));
}

function changes({ type, data }: ServerEvent): Change[] {
  const event = data as Fields;
  const student = event.student_id;
  switch (type) {
    case "participant_status": {
      if (typeof event.status !== "string") return [];
      const participant =
        typeof event.participant_id === "string" ? event.participant_id : undefined;
      return [{ student, patch: { status: event.status, participant_id: participant } }];
    }
    case "progress_batch":
      return ((event.participants ?? []) as Fields[]).map((item) => ({
        student: item.student_id,
        patch: { answered: count(item.answered), doubtful: count(item.doubtful) },
      }));
    case "violation":
      return [{ student, patch: { strikes: count(event.strikes) } }];
    case "focus_indicator":
      return [{ student, patch: { focus_indicators: count(event.count) } }];
    default:
      return [];
  }
}

function patched(row: Participant, patch: Partial<Participant>): Participant {
  const next = { ...row, ...defined(patch) };
  // Buka Blokir dan Buka Kembali menghitung ulang strike dari 0 (ADR-0030).
  if (next.status === "berlangsung" && (row.status === "diblokir" || row.status === "selesai")) {
    next.strikes = 0;
  }
  // Tenggat hanya untuk peserta yang mengerjakan, seperti di server (ADR-0025).
  return isRunning(next.status) ? next : { ...next, deadline: null };
}

/**
 * Daftar setelah `event`. `"reload"` bila isi event tidak cukup: siswa tidak ada di daftar, atau baru
 * mulai sehingga tenggatnya belum diketahui. Baris yang tidak berubah tetap objek yang sama.
 */
export function applyEvent(
  roster: Roster,
  event: ServerEvent,
): { roster: Roster; applied: Applied } {
  const pending = new Map(changes(event).map(({ student, patch }) => [student, patch]));
  if (pending.size === 0) return { roster, applied: undefined };
  let incomplete = false;
  const participants = roster.participants.map((row) => {
    const patch = pending.get(row.student_id);
    if (!patch) return row;
    pending.delete(row.student_id);
    const next = patched(row, patch);
    if (event.type === "participant_status" && isRunning(next.status) && !next.deadline) {
      incomplete = true;
    }
    return next;
  });
  return {
    roster: { ...roster, participants },
    applied: incomplete || pending.size > 0 ? "reload" : undefined,
  };
}

export type Filters = { status: Status | null; classId: string | null; search: string };

export type Summary = Record<Status | "total", number>;

/**
 * Peserta yang lolos saringan. Ringkasan dihitung sebelum saringan status (ADR-0025), sehingga angka
 * tiap kartu sama dengan jumlah baris saat kartu itu dipilih.
 */
export function select(
  participants: readonly Participant[],
  { status, classId, search }: Filters,
): { rows: Participant[]; summary: Summary } {
  const needle = search.trim().toLowerCase();
  const matches = (value: string | null | undefined) =>
    value?.toLowerCase().includes(needle) ?? false;
  const found = participants.filter(
    (row) =>
      (classId === null || row.class_id === classId) &&
      (needle === "" || matches(row.name) || matches(row.nisn) || matches(row.username)),
  );
  const summary: Summary = {
    total: found.length,
    terjadwal: 0,
    sudah_login: 0,
    berlangsung: 0,
    diblokir: 0,
    selesai: 0,
  };
  for (const row of found) summary[row.status as Status] += 1;
  return {
    rows: status === null ? found : found.filter((row) => row.status === status),
    summary,
  };
}

/** Kelas yang ada di daftar, urut seperti daftarnya. */
export function classOptions(participants: readonly Participant[]) {
  const names = new Map(participants.map((row) => [row.class_id, row.class_name]));
  return [...names].map(([value, label]) => ({ value, label }));
}
