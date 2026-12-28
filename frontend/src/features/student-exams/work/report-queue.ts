// Antrean laporan anti-cheat (FE §11.5; Q-134 a, Q-152 a), tanpa React. Laporan ditulis ke perangkat,
// lalu dikirim satu per satu menurut urutan kejadian sampai server menjawab. Jawaban siswa dikirim lebih
// dulu, karena pelanggaran terakhir dapat memblokir peserta dan jawaban sesudahnya ditolak.
import type { IndicatorType, ViolationType } from "@/shared/lib/anticheat";
import { ApiError } from "@/shared/lib/api-client";
import type { LocalExam, LocalReport } from "@/shared/lib/offline";

import type { IndicatorReceipt, ViolationReceipt } from "../api";

import { RETRY_MS, SignedOut } from "./answer-saver";

/** Server mengabaikan indikasi setelah jumlah ini (AC-04). */
const INDICATOR_MAX = 100;

export type ReportApi = {
  /** Mengirim jawaban yang tertunda; hasilnya tidak menghalangi laporan. */
  answersFirst: () => Promise<unknown>;
  violation: (report: LocalReport) => Promise<ViolationReceipt>;
  indicator: (report: LocalReport) => Promise<IndicatorReceipt>;
};

export type ReportView = {
  /** Hitungan server untuk pelanggaran terakhir yang terkirim. */
  strikes: { id: string; count: number; limit: number } | null;
  /** Peserta tidak lagi `berlangsung`; `status` `null` bila bukan peserta lagi. */
  stopped: { status: string | null } | null;
};

export class ReportQueue {
  private view: ReportView = { strikes: null, stopped: null };
  private readonly listeners = new Set<() => void>();
  private waiting: LocalReport[];
  private running: Promise<void> | null = null;
  private timer: ReturnType<typeof setTimeout> | undefined;
  private indicatorsFull = false;
  private stopped = false;

  constructor(
    private readonly api: ReportApi,
    private readonly local: Pick<LocalExam, "reports" | "queueReport" | "dropReport"> | null,
  ) {
    this.waiting = [...(local?.reports ?? [])];
  }

  readonly getView = (): ReportView => this.view;

  readonly subscribe = (listener: () => void): (() => void) => {
    this.listeners.add(listener);
    return () => this.listeners.delete(listener);
  };

  private update(change: Partial<ReportView>): void {
    this.view = { ...this.view, ...change };
    for (const listener of this.listeners) listener();
  }

  /** Aman dipanggil lagi. */
  start(): void {
    window.addEventListener("online", this.send);
    this.send();
  }

  /** Halaman ditinggalkan; sisanya dikirim saat ujian dibuka lagi. */
  stop(): void {
    clearTimeout(this.timer);
    window.removeEventListener("online", this.send);
  }

  /** Hasilnya ID laporan. */
  add(kind: "violation", type: ViolationType, at: Date): string;
  add(kind: "indicator", type: IndicatorType, at: Date): string;
  add(kind: LocalReport["kind"], type: string, at: Date): string {
    const report = { id: crypto.randomUUID(), kind, type, occurredAt: at.toISOString() };
    if (this.stopped || (kind === "indicator" && this.indicatorsFull)) return report.id;
    this.waiting.push(report);
    void (this.local?.queueReport(report) ?? Promise.resolve())
      .catch(() => undefined)
      .then(this.send);
    return report.id;
  }

  /** Satu putaran kiriman sebelum submit; yang gagal tetap di antrean. */
  async drain(): Promise<void> {
    this.send();
    await this.running;
  }

  private readonly send = (): void => {
    if (this.running || this.stopped || this.waiting.length === 0) return;
    clearTimeout(this.timer);
    this.running = this.run().finally(() => {
      this.running = null;
    });
  };

  private async run(): Promise<void> {
    while (this.waiting.length > 0 && !this.stopped) {
      const report = this.waiting[0] as LocalReport;
      try {
        await this.deliver(report);
      } catch (error) {
        if (this.settle(error)) return;
      }
      this.waiting = this.waiting.filter((item) => item !== report);
      await this.drop(report);
    }
  }

  private async deliver(report: LocalReport): Promise<void> {
    if (report.kind === "indicator") {
      if (this.indicatorsFull) return;
      const { count } = await this.api.indicator(report);
      this.indicatorsFull = count >= INDICATOR_MAX;
      return;
    }
    await this.api.answersFirst();
    const { strikes, strike_limit, status } = await this.api.violation(report);
    this.update({ strikes: { id: report.id, count: strikes, limit: strike_limit } });
    if (status !== "berlangsung") this.halt(status);
  }

  /** `true` bila laporan tetap di antrean. */
  private settle(error: unknown): boolean {
    if (error instanceof SignedOut || (error instanceof ApiError && error.status === 401)) {
      this.stopped = true;
      return true;
    }
    if (!(error instanceof ApiError) || error.status === 429 || error.status >= 500) {
      const wait = error instanceof ApiError ? error.retryAfter : null;
      this.timer = setTimeout(this.send, wait === null ? RETRY_MS : wait * 1_000);
      return true;
    }
    if (error.code === "invalid_transition") {
      const { status } = error.details;
      this.halt(typeof status === "string" ? status : null);
    } else if (error.code === "not_found") {
      this.halt(null);
    }
    // Ditolak untuk seterusnya: dibuang.
    return false;
  }

  private async drop({ id }: LocalReport): Promise<void> {
    await this.local?.dropReport(id).catch(() => undefined);
  }

  /** Sisa laporan dibuang: setelah blokir dibuka, kejadian lama tidak boleh menjadi strike baru. */
  private halt(status: string | null): void {
    this.stopped = true;
    for (const report of this.waiting.splice(0)) void this.drop(report);
    this.update({ stopped: { status } });
  }
}
