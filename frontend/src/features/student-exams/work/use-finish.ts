// Mengumpulkan ujian (FE §11.2; Q-146, Q-149 a): sisa jawaban dikirim dulu, lalu submit dengan satu
// kunci idempoten selama halaman terbuka, sehingga kiriman ulang tidak pernah menilai dua kali.
import { useRef, useState } from "react";

import { errorMessage } from "@/shared/lib/api-client";

import { useSubmitExam } from "../queries";

import { type AnswerSaver, type Stopped, stoppedBy } from "./answer-saver";

export type FinishResult =
  | { kind: "done" }
  /** Masih ada jawaban yang belum diterima server; belum submit. */
  | { kind: "unsent" }
  | { kind: "failed"; message: string }
  /** Batas submit sudah lewat (EXM-10). */
  | { kind: "closed" }
  | { kind: "stopped"; stopped: Extract<Stopped, { reason: "not_running" }> };

export function useFinish(id: string, saver: AnswerSaver): () => Promise<FinishResult> {
  const submit = useSubmitExam(id);
  const [key] = useState(() => crypto.randomUUID());
  const running = useRef<Promise<FinishResult> | null>(null);

  async function run(): Promise<FinishResult> {
    const sent = await saver.drain();
    const { stopped } = saver.getView();
    if (stopped?.reason === "not_running") return { kind: "stopped", stopped };
    // Jawaban sudah ditolak karena waktu habis: yang tersimpan tetap dikumpulkan.
    if (!sent && stopped === null) return { kind: "unsent" };
    try {
      await submit.mutateAsync(key);
      return { kind: "done" };
    } catch (error) {
      const reason = stoppedBy(error);
      if (reason?.reason === "time_over") return { kind: "closed" };
      if (reason) return { kind: "stopped", stopped: reason };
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
