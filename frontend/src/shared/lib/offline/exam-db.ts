// Database ujian di perangkat (FE §11.3; ADR-0017): satu database per siswa. Dexie hanya dimuat lewat
// `./index`, agar tidak masuk JS awal `/exam` (FE §4).
import Dexie, { type Table } from "dexie";

import { inTime } from "./in-time";

/** Ujian yang sedang dikerjakan di perangkat ini. Isi soal tidak disimpan (Q-150). */
type PaperRow = { participantId: string; examId: string; fetchedAt: number };
type AnswerRow = {
  participantId: string;
  questionId: string;
  value: unknown;
  doubtful: boolean;
  version: number;
  status: "pending" | "synced";
  updatedAt: number;
};
type OutboxRow = {
  /** Juga menjadi `Idempotency-Key` submit. */
  clientEventId: string;
  participantId: string;
  kind: "submit";
  createdAt: number;
};

export type LocalAnswer = { question: string; value: unknown; doubtful: boolean; version: number };

/** Data satu peserta di perangkat ini. */
export type LocalExam = {
  /** Jawaban yang belum dipastikan diterima server saat halaman dibuka. */
  pending: LocalAnswer[];
  /** Kunci submit yang masih menunggu dikirim. */
  submitKey: string | null;
  save: (answer: LocalAnswer & { synced: boolean }) => Promise<void>;
  queueSubmit: (key: string) => Promise<void>;
  cancelSubmit: () => Promise<void>;
  /** Menghapus data peserta ini, dan databasenya bila tidak ada ujian lain. */
  clear: () => Promise<void>;
};

class ExamDb extends Dexie {
  papers!: Table<PaperRow, string>;
  answers!: Table<AnswerRow, [string, string]>;
  outbox!: Table<OutboxRow, string>;

  constructor(name: string) {
    super(name);
    this.version(1).stores({
      papers: "participantId",
      answers: "[participantId+questionId], participantId",
      outbox: "clientEventId, participantId",
    });
  }

  async forget(participants: string[]): Promise<void> {
    await this.transaction("rw", this.papers, this.answers, this.outbox, async () => {
      await this.papers.bulkDelete(participants);
      await this.answers.where("participantId").anyOf(participants).delete();
      await this.outbox.where("participantId").anyOf(participants).delete();
    });
    if ((await this.papers.count()) > 0) return;
    if (current === this) current = null;
    await this.delete();
  }
}

/** Satu koneksi per halaman, agar menghapus database tidak menunggu koneksi sendiri. */
let current: ExamDb | null = null;

function connect(name: string): ExamDb {
  if (current?.name === name) return current;
  current?.close();
  current = new ExamDb(name);
  return current;
}

/** Membuka, membersihkan, dan menghapus berjalan bergantian, agar database tidak dihapus saat dibuka. */
let tail: Promise<unknown> = Promise.resolve();
function inTurn<T>(run: () => Promise<T>): Promise<T> {
  const next = tail.then(() => inTime(run()));
  tail = next.catch(() => undefined);
  return next;
}

export const openExam = (name: string, participantId: string, examId: string): Promise<LocalExam> =>
  inTurn(() => open(name, participantId, examId));

async function open(name: string, participantId: string, examId: string): Promise<LocalExam> {
  const db = connect(name);
  await db.open();
  await db.papers.put({ participantId, examId, fetchedAt: Date.now() });
  const rows = await db.answers.where("participantId").equals(participantId).toArray();
  const submit = await db.outbox.where("participantId").equals(participantId).first();
  return {
    pending: rows
      .filter((row) => row.status === "pending")
      .map(({ questionId, value, doubtful, version }) => ({
        question: questionId,
        value,
        doubtful,
        version,
      })),
    submitKey: submit?.clientEventId ?? null,
    save: async ({ question, value, doubtful, version, synced }) => {
      await db.answers.put({
        participantId,
        questionId: question,
        value,
        doubtful,
        version,
        status: synced ? "synced" : "pending",
        updatedAt: Date.now(),
      });
    },
    queueSubmit: async (key) => {
      await db.outbox.put({
        clientEventId: key,
        participantId,
        kind: "submit",
        createdAt: Date.now(),
      });
    },
    cancelSubmit: async () => {
      await db.outbox.where("participantId").equals(participantId).delete();
    },
    clear: () => inTurn(() => db.forget([participantId])),
  };
}

/** Menghapus ujian yang `isOver`, lalu mengembalikan ID ujian yang submit-nya masih menunggu. */
export const tidyExams = (name: string, isOver: (examId: string) => boolean): Promise<string[]> =>
  inTurn(() => tidy(name, isOver));

async function tidy(name: string, isOver: (examId: string) => boolean): Promise<string[]> {
  if (!(await Dexie.exists(name))) return [];
  const db = connect(name);
  const papers = await db.papers.toArray();
  const waiting = new Set((await db.outbox.toArray()).map((row) => row.participantId));
  const over = papers.filter((paper) => isOver(paper.examId));
  if (over.length > 0) await db.forget(over.map((paper) => paper.participantId));
  return papers
    .filter((paper) => !over.includes(paper) && waiting.has(paper.participantId))
    .map((paper) => paper.examId);
}

export async function countExams(name: string): Promise<number> {
  return (await Dexie.exists(name)) ? connect(name).papers.count() : 0;
}
