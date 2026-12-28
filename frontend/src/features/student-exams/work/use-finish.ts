// Mengumpulkan ujian (FE §11.2, §11.3; Q-146, Q-149 a, Q-150 a): permintaan submit dicatat di perangkat,
// sisa jawaban dan laporan pelanggaran dikirim, lalu submit. Kuncinya sama sampai server menjawab, juga setelah halaman dimuat
// ulang, sehingga kiriman ulang tidak pernah menilai dua kali.
import { useRef, useState } from "react";

import { ApiError, errorMessage } from "@/shared/lib/api-client";
import type { LocalExam } from "@/shared/lib/offline";

import { useSubmitExam } from "../queries";

import { type AnswerSaver, type Stopped, stoppedBy } from "./answer-saver";
import type { ReportQueue } from "./report-queue";

export type FinishResult =
  | { kind: "done" }
  /** Koneksi atau server terganggu: submit menunggu di perangkat dan dicoba lagi. */
  | { kind: "waiting" }
  /** Server menolak submit; tidak dicoba lagi sendiri. */
  | { kind: "failed"; message: string }
  /** Batas submit sudah lewat (EXM-10). */
  | { kind: "closed" }
  | { kind: "stopped"; stopped: Exclude<Stopped, { reason: "time_over" }> };

const ignore = () => undefined;

export function useFinish(
  id: string,
  saver: AnswerSaver,
  reports: ReportQueue,
  local: LocalExam | null,
): () => Promise<FinishResult> {
  const submit = useSubmitExam(id);
  const [key] = useState(() => local?.submitKey ?? crypto.randomUUID());
  const running = useRef<Promise<FinishResult> | null>(null);

  async function run(): Promise<FinishResult> {
    await local?.queueSubmit(key).catch(ignore);
    const sent = await saver.drain();
    const { stopped } = saver.getView();
    if (stopped && stopped.reason !== "time_over") return { kind: "stopped", stopped };
    // Jawaban sudah ditolak karena waktu habis: yang tersimpan tetap dikumpulkan.
    if (!sent && stopped === null) return { kind: "waiting" };
    // Laporan yang gagal terkirim tidak menghalangi pengumpulan.
    await reports.drain();
    const halted = reports.getView().stopped;
    if (halted) return { kind: "stopped", stopped: { reason: "not_running", ...halted } };
    try {
      await submit.mutateAsync(key);
      await local?.clear().catch(ignore);
      return { kind: "done" };
    } catch (error) {
      const reason = stoppedBy(error);
      if (reason?.reason === "time_over") {
        await local?.clear().catch(ignore);
        return { kind: "closed" };
      }
      if (reason) return { kind: "stopped", stopped: reason };
      if (!(error instanceof ApiError) || error.status >= 500 || error.status === 429) {
        return { kind: "waiting" };
      }
      await local?.cancelSubmit().catch(ignore);
      return { kind: "failed", message: errorMessage(error) };
    }
  }

  return () => {
    running.current ??= run().finally(() => {
      running.current = null;
    });
    return running.current;
  };
}
