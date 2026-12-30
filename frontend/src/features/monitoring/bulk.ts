// Tindakan massal pengawas (PRD PRC-05, PRC-07; Q-170 opsi a).
import type { Outcome, Participant } from "./api";
import type { Status } from "./roster";

export const BULK_ACTIONS = ["unblock", "force_submit"] as const;
export type BulkAction = (typeof BULK_ACTIONS)[number];

/** Yang ditawarkan dialognya: kartu *Diblokir* dan kartu *Sedang Ujian*. */
const STATUS: Record<BulkAction, Status> = { unblock: "diblokir", force_submit: "berlangsung" };

export type Candidate = Participant & { participant_id: string };

export function candidates(action: BulkAction, participants: readonly Participant[]): Candidate[] {
  return participants.filter(
    (row): row is Candidate => row.status === STATUS[action] && !!row.participant_id,
  );
}

export function search(rows: readonly Candidate[], text: string): readonly Candidate[] {
  const needle = text.trim().toLowerCase();
  if (needle === "") return rows;
  return rows.filter((row) =>
    [row.name, row.nisn, row.class_name, row.room_name].some((value) =>
      value?.toLowerCase().includes(needle),
    ),
  );
}

/** 100% hanya bila semua soal terjawab. */
export function answeredPercent({ answered, question_count: total }: Participant): number {
  return total > 0 ? Math.min(100, Math.floor((answered / total) * 100)) : 0;
}

/** ID terbanyak per permintaan (Q-170). */
export const BATCH_MAX = 200;

export type Batch = { ids: string[]; key: string };

/** Kunci dibuat sekali per potongan, sehingga kiriman ulangnya tidak menindak dua kali. */
export function batches(ids: readonly string[]): Batch[] {
  return Array.from({ length: Math.ceil(ids.length / BATCH_MAX) }, (_, n) => ({
    ids: ids.slice(n * BATCH_MAX, (n + 1) * BATCH_MAX),
    key: crypto.randomUUID(),
  }));
}

export type Named = { id: string; label: string; message: string };

/** Yang dilewati, dengan nama siswanya. */
export function named(
  skipped: Outcome["skipped"],
  participants: readonly Participant[],
  explain: (reason: string) => string,
): Named[] {
  const names = new Map(participants.map((row) => [row.participant_id, row.name]));
  return skipped.map(({ id, reason }) => ({
    id,
    label: names.get(id) ?? id,
    message: explain(reason),
  }));
}
