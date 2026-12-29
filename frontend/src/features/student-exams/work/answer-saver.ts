// Antrean simpan jawaban halaman pengerjaan (PRD STU-05, 06; FE §11.3; Q-149 a, Q-150 a), tanpa React.
//
// - Setiap perubahan menaikkan versi: `max(versi server, versi lokal) + 1`.
// - Serial per soal: jawaban baru menunggu kiriman soal itu selesai, lalu versi terakhir dikirim.
// - Kiriman gagal diulang tiap 10 detik, saat koneksi pulih, dan saat jendela tampil lagi, lewat
//   `sync`.
// - `applied: false`: server sudah punya versi yang sama atau lebih baru, jadi dianggap tersimpan.
// - Setiap perubahan disimpan di perangkat sebelum dikirim, sehingga bertahan saat halaman dimuat
//   ulang. Bila penyimpanan perangkat gagal, jawaban tetap ada di memori (`kept: false`).
import type { AnswerValue } from "@/shared/lib/answer-value";
import { ApiError } from "@/shared/lib/api-client";
import type { LocalAnswer, LocalExam } from "@/shared/lib/offline";

import type { AnswerDraft, ExamState, SyncResult } from "../api";

export const RETRY_MS = 10_000;
export const SYNC_MAX = 200;
/** Jawaban yang tertunda selama ini memunculkan pita (FE §11.3). */
export const OVERDUE_MS = 10_000;
/** Batas body server 2 MB (Q-145); sisanya untuk pembungkus JSON. */
const SYNC_BYTES = 1_500_000;

export type Answer = {
  value: AnswerValue;
  doubtful: boolean;
  /** Versi isi di layar; 0 = belum pernah dijawab. */
  version: number;
  /** Versi di layar yang sudah diterima server. */
  saved: number;
  /** Server menolak isi ini; tidak dikirim ulang sampai diubah. */
  rejected: boolean;
};

/** Alasan antrean berhenti untuk seterusnya. */
export type Stopped =
  | { reason: "time_over" }
  /** Sesi berakhir atau pengguna lain masuk; jawaban tetap ada di perangkat ini. */
  | { reason: "signed_out" }
  /** Peserta tidak lagi `berlangsung`; `status` dari server, `null` bila bukan peserta lagi. */
  | { reason: "not_running"; status: string | null };

export type SaverView = {
  answers: ReadonlyMap<string, Answer>;
  /** Jawaban yang belum diterima server. */
  pending: number;
  /** Kiriman terakhir gagal dan akan diulang. */
  failing: boolean;
  /** Ada jawaban yang tertunda lebih dari 10 detik. */
  overdue: boolean;
  sending: boolean;
  /** Jawaban tersimpan di perangkat ini. */
  kept: boolean;
  stopped: Stopped | null;
};

export type SaverApi = {
  save: (draft: AnswerDraft) => Promise<{ applied: boolean; version: number }>;
  sync: (drafts: AnswerDraft[]) => Promise<SyncResult[]>;
};

/** Pengguna yang masuk bukan lagi pemilik antrean ini. */
export class SignedOut extends Error {}

const BLANK: Answer = { value: null, doubtful: false, version: 0, saved: 0, rejected: false };

/** Galat yang membuat pengerjaan tidak dapat dilanjutkan, atau `null` bila kiriman boleh diulang. */
export function stoppedBy(error: unknown): Stopped | null {
  if (error instanceof SignedOut) return { reason: "signed_out" };
  if (!(error instanceof ApiError)) return null;
  // Sesi sudah berakhir; `api-client` telah mencoba refresh.
  if (error.status === 401) return { reason: "signed_out" };
  if (error.code === "time_over") return { reason: "time_over" };
  if (error.code === "invalid_transition") {
    const { status } = error.details;
    return { reason: "not_running", status: typeof status === "string" ? status : null };
  }
  if (error.code === "not_found" && error.details.entity === "exam") {
    return { reason: "not_running", status: null };
  }
  return null;
}

function isRejection(error: unknown): boolean {
  return (
    error instanceof ApiError && (error.code === "validation_failed" || error.code === "not_found")
  );
}

export class AnswerSaver {
  private view: SaverView = {
    answers: new Map(),
    pending: 0,
    failing: false,
    overdue: false,
    sending: false,
    kept: false,
    stopped: null,
  };
  private readonly listeners = new Set<() => void>();
  /** Versi tertinggi yang diketahui ada di server, per soal. */
  private readonly server = new Map<string, number>();
  /** Kiriman yang sedang berjalan, per soal. */
  private readonly sending = new Map<string, Promise<void>>();
  private readonly delayed = new Map<string, ReturnType<typeof setTimeout>>();
  /** Sejak kapan (`performance.now()`) sebuah soal punya isi yang belum terkirim. */
  private readonly since = new Map<string, number>();
  private overdueTimer: ReturnType<typeof setTimeout> | undefined;
  /** Penulisan terakhir ke perangkat; IndexedDB menulis berurutan. */
  private written: Promise<void> | null = null;
  private retry: ReturnType<typeof setInterval> | null = null;
  private leaving = false;

  constructor(
    private readonly api: SaverApi,
    private readonly local: Pick<LocalExam, "save"> | null = null,
  ) {
    this.view = { ...this.view, kept: local !== null };
  }

  readonly getView = (): SaverView => this.view;

  readonly subscribe = (listener: () => void): (() => void) => {
    this.listeners.add(listener);
    return () => this.listeners.delete(listener);
  };

  answer(question: string): Answer {
    return this.view.answers.get(question) ?? BLANK;
  }

  /** Memasang pengulang; aman dipanggil lagi. */
  start(): void {
    this.leaving = false;
    if (this.retry !== null) return;
    this.retry = setInterval(this.flush, RETRY_MS);
    window.addEventListener("online", this.flush);
    document.addEventListener("visibilitychange", this.onVisible);
    this.flush();
  }

  /** Halaman ditinggalkan: pengulang dilepas setelah semua sisa jawaban terkirim. */
  stop(): void {
    this.leaving = true;
    this.flush();
    this.detachIfDone();
  }

  private detachIfDone(): void {
    if (!this.leaving || (this.view.pending > 0 && !this.view.stopped)) return;
    if (this.retry !== null) clearInterval(this.retry);
    this.retry = null;
    window.removeEventListener("online", this.flush);
    document.removeEventListener("visibilitychange", this.onVisible);
  }

  /** Jawaban tersimpan dari `/state`. Isi di layar hanya diganti bila server lebih baru dan tidak ada
   * perubahan yang belum terkirim. */
  merge(saved: ExamState["answers"]): void {
    const answers = new Map(this.view.answers);
    for (const item of saved) {
      this.know(item.question_id, item.version);
      const mine = answers.get(item.question_id) ?? BLANK;
      if (this.isPending(mine) || item.version <= mine.version) continue;
      answers.set(item.question_id, {
        value: item.value as AnswerValue,
        doubtful: item.doubtful,
        version: item.version,
        saved: item.version,
        rejected: false,
      });
    }
    this.update({ answers });
  }

  /** Jawaban yang tersisa di perangkat ini. Dipanggil setelah `merge`: versi yang sama atau lebih tinggi
   * di server menang (Q-150). */
  restore(pending: LocalAnswer[]): void {
    const answers = new Map(this.view.answers);
    for (const { question, value, doubtful, version } of pending) {
      const saved = this.server.get(question) ?? 0;
      if (version <= saved) continue;
      answers.set(question, {
        value: value as AnswerValue,
        doubtful,
        version,
        saved,
        rejected: false,
      });
      this.since.set(question, -OVERDUE_MS);
    }
    this.update({ answers });
  }

  /** Mengubah jawaban atau tanda ragu-ragu; `delay` menunda kiriman (mengetik uraian). */
  set(question: string, change: { value?: AnswerValue; doubtful?: boolean }, delay = 0): void {
    if (this.view.stopped) return;
    const mine = this.answer(question);
    const version = Math.max(this.server.get(question) ?? 0, mine.version) + 1;
    this.put(question, { ...mine, ...change, version, rejected: false });
    this.cancelDelay(question);
    if (delay > 0) {
      this.delayed.set(
        question,
        setTimeout(() => {
          this.delayed.delete(question);
          this.send(question);
        }, delay),
      );
    } else {
      this.send(question);
    }
  }

  /** Mengirim sekarang jawaban yang masih ditunda. */
  sendNow(question: string): void {
    if (!this.delayed.has(question)) return;
    this.cancelDelay(question);
    this.send(question);
  }

  /** Mengirim semua jawaban yang belum diterima server dan tidak sedang dikirim. */
  readonly flush = (): void => {
    if (this.view.stopped) return;
    for (const question of [...this.delayed.keys()]) this.cancelDelay(question);
    const waiting = [...this.view.answers].filter(
      ([question, mine]) => this.isPending(mine) && !this.sending.has(question),
    );
    for (const batch of batches(waiting.map(([question]) => this.draft(question)))) {
      this.sendBatch(batch);
    }
  };

  /**
   * Mengirim semua sisa jawaban sebelum submit. `true` bila tidak ada lagi yang menunggu; `false` bila
   * kiriman gagal atau antrean berhenti.
   */
  async drain(): Promise<boolean> {
    this.flush();
    while (this.sending.size > 0) {
      await Promise.all(this.sending.values());
      if (this.view.failing || this.view.stopped) break;
      this.flush();
    }
    return this.view.pending === 0 && this.view.stopped === null;
  }

  private readonly onVisible = () => {
    if (document.visibilityState === "visible") this.flush();
  };

  private isPending(answer: Answer): boolean {
    return answer.saved < answer.version && !answer.rejected;
  }

  private know(question: string, version: number): void {
    this.server.set(question, Math.max(this.server.get(question) ?? 0, version));
  }

  private cancelDelay(question: string): void {
    clearTimeout(this.delayed.get(question));
    this.delayed.delete(question);
  }

  private draft(question: string): AnswerDraft {
    const { value, doubtful, version } = this.answer(question);
    return { question_id: question, value, doubtful, version };
  }

  private send(question: string): void {
    if (this.view.stopped || this.sending.has(question)) return;
    if (!this.isPending(this.answer(question))) return;
    const draft = this.draft(question);
    this.track([question], async () => {
      if (this.written) await this.written;
      try {
        this.settle(draft, await this.api.save(draft));
      } catch (error) {
        if (isRejection(error) && !stoppedBy(error)) this.reject(draft);
        else throw error;
      }
    });
  }

  private sendBatch(batch: AnswerDraft[]): void {
    this.track(
      batch.map((draft) => draft.question_id),
      async () => {
        if (this.written) await this.written;
        const results = await this.api.sync(batch);
        batch.forEach((draft, index) => {
          const result = results[index];
          if (!result || result.error) this.reject(draft);
          else this.settle(draft, { applied: result.applied, version: result.version ?? 0 });
        });
      },
    );
  }

  private track(questions: string[], run: () => Promise<void>): void {
    const task = (async () => {
      let ok = true;
      let change: Partial<SaverView> = { failing: false };
      try {
        await run();
      } catch (error) {
        ok = false;
        change = { failing: true, stopped: this.view.stopped ?? stoppedBy(error) };
      }
      for (const question of questions) this.sending.delete(question);
      this.update(change);
      // Perubahan yang dibuat selama kiriman berjalan; yang ditunda menunggu jedanya sendiri.
      if (ok)
        for (const question of questions) if (!this.delayed.has(question)) this.send(question);
    })();
    for (const question of questions) this.sending.set(question, task);
    this.update({});
  }

  private settle(draft: AnswerDraft, reply: { applied: boolean; version: number }): void {
    this.know(draft.question_id, reply.version);
    const mine = this.answer(draft.question_id);
    if (mine.version === draft.version) {
      this.put(draft.question_id, { ...mine, saved: draft.version });
      return;
    }
    // Ada perubahan baru selama kiriman: versinya harus melampaui versi server.
    this.since.delete(draft.question_id);
    this.put(draft.question_id, {
      ...mine,
      saved: draft.version,
      version: Math.max(mine.version, reply.version + 1),
    });
  }

  private reject(draft: AnswerDraft): void {
    const mine = this.answer(draft.question_id);
    if (mine.version === draft.version) this.put(draft.question_id, { ...mine, rejected: true });
  }

  private put(question: string, answer: Answer): void {
    this.update({ answers: new Map(this.view.answers).set(question, answer) });
    if (!this.local) return;
    const { value, doubtful, version, saved } = answer;
    this.written = this.local
      .save({ question, value, doubtful, version, synced: saved >= version })
      .catch(() => this.update({ kept: false }));
  }

  private update(change: Partial<SaverView>): void {
    const view = { ...this.view, ...change, pending: 0, sending: this.sending.size > 0 };
    const now = performance.now();
    let oldest = Infinity;
    for (const [question, answer] of view.answers) {
      if (!this.isPending(answer)) {
        this.since.delete(question);
        continue;
      }
      view.pending += 1;
      const since = this.since.get(question) ?? now;
      this.since.set(question, since);
      oldest = Math.min(oldest, since);
    }
    const left = oldest + OVERDUE_MS - now;
    view.overdue = left <= 0;
    clearTimeout(this.overdueTimer);
    if (left > 0 && left < Infinity) {
      this.overdueTimer = setTimeout(() => this.update({}), left);
    }
    this.view = view;
    for (const listener of this.listeners) listener();
    this.detachIfDone();
  }
}

/** Membagi kiriman menurut jumlah dan ukuran body. */
export function batches(drafts: AnswerDraft[]): AnswerDraft[][] {
  const encoder = new TextEncoder();
  const result: AnswerDraft[][] = [];
  let bytes = 0;
  for (const draft of drafts) {
    const size = encoder.encode(JSON.stringify(draft)).length;
    const last = result.at(-1);
    if (!last || last.length >= SYNC_MAX || bytes + size > SYNC_BYTES) {
      result.push([draft]);
      bytes = size;
    } else {
      last.push(draft);
      bytes += size;
    }
  }
  return result;
}
