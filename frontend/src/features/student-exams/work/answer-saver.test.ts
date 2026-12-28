import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { ApiError } from "@/shared/lib/api-client";

import type { AnswerDraft, SyncResult } from "../api";

import { AnswerSaver, batches, OVERDUE_MS, RETRY_MS, SignedOut, SYNC_MAX } from "./answer-saver";

type Reply = { applied: boolean; version: number };

function fail(status: number, code: string, details: Record<string, unknown> = {}) {
  return new ApiError(status, { code, message: "", details } as never);
}

/** Kiriman tunggal yang dijawab satu per satu oleh tes. */
function manual() {
  const calls: { draft: AnswerDraft; ok: (reply?: Reply) => void; no: (e: unknown) => void }[] = [];
  const save = vi.fn(
    (draft: AnswerDraft) =>
      new Promise<Reply>((resolve, reject) => {
        const ok = (reply = { applied: true, version: draft.version }) => resolve(reply);
        calls.push({ draft, ok, no: reject });
      }),
  );
  return { calls, save };
}

const accept = (drafts: AnswerDraft[]): SyncResult[] =>
  drafts.map((d) => ({
    question_id: d.question_id,
    applied: true,
    version: d.version,
    error: null,
  }));

const settle = () => vi.advanceTimersByTimeAsync(0);

beforeEach(() => vi.useFakeTimers());
afterEach(() => vi.useRealTimers());

describe("jawaban di perangkat (STU-06; FE §11.3; Q-150 a)", () => {
  /** Penyimpanan perangkat yang mencatat urutan tulis dan kirim. */
  function device() {
    const log: string[] = [];
    const local = {
      save: vi.fn(async (row: { question: string; version: number; synced: boolean }) => {
        await Promise.resolve();
        log.push(`tulis ${row.question} v${row.version}${row.synced ? " tersimpan" : ""}`);
      }),
    };
    const save = vi.fn(async (draft: AnswerDraft) => {
      log.push(`kirim ${draft.question_id} v${draft.version}`);
      return { applied: true, version: draft.version };
    });
    return { log, local, save };
  }

  it("ditulis ke perangkat sebelum dikirim, lalu ditandai tersimpan", async () => {
    const { log, local, save } = device();
    const saver = new AnswerSaver({ save, sync: vi.fn() }, local);
    saver.set("q1", { value: "a" });
    await settle();
    expect(log).toEqual(["tulis q1 v1", "kirim q1 v1", "tulis q1 v1 tersimpan"]);
    expect(saver.getView().kept).toBe(true);
  });

  it("uraian yang belum dikirim sudah tertulis di perangkat", async () => {
    const { log, local, save } = device();
    const saver = new AnswerSaver({ save, sync: vi.fn() }, local);
    saver.set("q1", { value: "k" }, 1_000);
    await settle();
    expect(log).toEqual(["tulis q1 v1"]);
  });

  it("dibuka lagi: hanya versi di atas server yang dipulihkan dan langsung dikirim", async () => {
    const sync = vi.fn(async (drafts: AnswerDraft[]) => accept(drafts));
    const saver = new AnswerSaver({ save: vi.fn(), sync });
    saver.merge([
      { question_id: "q1", version: 7, value: "perangkat baru", doubtful: false },
      { question_id: "q2", version: 5, value: "server", doubtful: false },
    ]);
    saver.restore([
      { question: "q1", value: "lama", doubtful: false, version: 6 },
      { question: "q2", value: "sama", doubtful: false, version: 5 },
      { question: "q3", value: "tertunda", doubtful: true, version: 2 },
    ]);
    expect(saver.answer("q1").value).toBe("perangkat baru");
    expect(saver.answer("q2").value).toBe("server");
    expect(saver.getView()).toMatchObject({ pending: 1, overdue: true });
    saver.start();
    await settle();
    expect(sync.mock.calls).toEqual([
      [[{ question_id: "q3", value: "tertunda", doubtful: true, version: 2 }]],
    ]);
    expect(saver.getView()).toMatchObject({ pending: 0, overdue: false });
    saver.stop();
  });

  it("pita baru perlu setelah tertunda 10 detik", async () => {
    const save = vi.fn().mockRejectedValue(new TypeError("offline"));
    const saver = new AnswerSaver({ save, sync: vi.fn() });
    saver.set("q1", { value: "a" });
    await vi.advanceTimersByTimeAsync(OVERDUE_MS - 1);
    saver.set("q1", { value: "b" });
    expect(saver.getView().overdue).toBe(false);
    await vi.advanceTimersByTimeAsync(1);
    expect(saver.getView().overdue).toBe(true);
  });

  it("penyimpanan perangkat gagal: jawaban tetap dikirim", async () => {
    const { save } = device();
    const local = { save: vi.fn().mockRejectedValue(new Error("penuh")) };
    const saver = new AnswerSaver({ save, sync: vi.fn() }, local);
    saver.set("q1", { value: "a" });
    await settle();
    expect(save).toHaveBeenCalledTimes(1);
    expect(saver.getView()).toMatchObject({ pending: 0, kept: false });
  });
});

describe("antrean simpan jawaban (STU-05; Q-149 a)", () => {
  it("serial per soal: perubahan selama kiriman menunggu, lalu hanya versi terakhir dikirim", async () => {
    const { calls, save } = manual();
    const saver = new AnswerSaver({ save, sync: vi.fn() });
    saver.set("q1", { value: "a" });
    saver.set("q1", { value: "b" });
    saver.set("q1", { value: "c" });
    saver.set("q2", { value: "x" });
    expect(calls.map((c) => [c.draft.question_id, c.draft.value])).toEqual([
      ["q1", "a"],
      ["q2", "x"],
    ]);
    calls[0]?.ok();
    await settle();
    expect(calls[2]?.draft).toEqual({
      question_id: "q1",
      value: "c",
      doubtful: false,
      version: 3,
    });
    expect(saver.getView().pending).toBe(2);
    calls[1]?.ok();
    calls[2]?.ok();
    await settle();
    expect(saver.getView()).toMatchObject({ pending: 0, failing: false });
    expect(save).toHaveBeenCalledTimes(3);
  });

  it("versi melanjutkan versi server, dan ragu-ragu tidak mengubah isi", () => {
    const { calls, save } = manual();
    const saver = new AnswerSaver({ save, sync: vi.fn() });
    saver.merge([{ question_id: "q1", version: 7, value: "a", doubtful: false }]);
    saver.set("q1", { doubtful: true });
    expect(calls[0]?.draft).toEqual({
      question_id: "q1",
      value: "a",
      doubtful: true,
      version: 8,
    });
  });

  it("applied false dianggap tersimpan; perubahan berikutnya melampaui versi server", async () => {
    const { calls, save } = manual();
    const saver = new AnswerSaver({ save, sync: vi.fn() });
    saver.set("q1", { value: "a" });
    calls[0]?.ok({ applied: false, version: 9 });
    await settle();
    expect(saver.getView().pending).toBe(0);
    // Isi yang lebih baru dari perangkat lain masuk lewat `/state`.
    saver.merge([{ question_id: "q1", version: 9, value: "z", doubtful: false }]);
    expect(saver.answer("q1").value).toBe("z");
    saver.set("q1", { value: "b" });
    expect(calls[1]?.draft.version).toBe(10);
  });

  it("applied false saat ada perubahan baru: perubahan itu dikirim di atas versi server", async () => {
    const { calls, save } = manual();
    const saver = new AnswerSaver({ save, sync: vi.fn() });
    saver.set("q1", { value: "a" });
    saver.set("q1", { value: "b" });
    calls[0]?.ok({ applied: false, version: 9 });
    await settle();
    expect(calls[1]?.draft).toMatchObject({ value: "b", version: 10 });
  });

  it("state lama tidak menimpa perubahan yang belum terkirim", () => {
    const { save } = manual();
    const saver = new AnswerSaver({ save, sync: vi.fn() });
    saver.set("q1", { value: "baru" });
    saver.merge([{ question_id: "q1", version: 5, value: "lama", doubtful: false }]);
    expect(saver.answer("q1").value).toBe("baru");
  });

  it("gagal → ditandai belum tersimpan, lalu diulang lewat sync tiap 10 detik", async () => {
    const save = vi.fn().mockRejectedValue(new TypeError("offline"));
    const sync = vi.fn().mockRejectedValueOnce(new TypeError("offline")).mockImplementation(accept);
    const saver = new AnswerSaver({ save, sync: async (d) => sync(d) });
    saver.start();
    saver.set("q1", { value: "a" });
    saver.set("q2", { value: "b" });
    await settle();
    expect(saver.getView()).toMatchObject({ pending: 2, failing: true });
    await vi.advanceTimersByTimeAsync(RETRY_MS);
    expect(sync).toHaveBeenCalledTimes(1);
    expect(saver.getView()).toMatchObject({ pending: 2, failing: true });
    await vi.advanceTimersByTimeAsync(RETRY_MS);
    expect(sync.mock.calls[1]?.[0]).toHaveLength(2);
    expect(saver.getView()).toMatchObject({ pending: 0, failing: false });
    await vi.advanceTimersByTimeAsync(RETRY_MS);
    expect(sync).toHaveBeenCalledTimes(2);
    saver.stop();
  });

  it("koneksi pulih → langsung diulang", async () => {
    const save = vi.fn().mockRejectedValue(new TypeError("offline"));
    const sync = vi.fn(async (drafts: AnswerDraft[]) => accept(drafts));
    const saver = new AnswerSaver({ save, sync });
    saver.start();
    saver.set("q1", { value: "a" });
    await settle();
    window.dispatchEvent(new Event("online"));
    await settle();
    expect(saver.getView().pending).toBe(0);
    saver.stop();
  });

  it("halaman ditinggalkan: tetap diulang sampai terkirim, lalu berhenti", async () => {
    const save = vi.fn().mockRejectedValue(new TypeError("offline"));
    const sync = vi.fn().mockRejectedValueOnce(new TypeError("offline")).mockImplementation(accept);
    const saver = new AnswerSaver({ save, sync: async (d) => sync(d) });
    saver.start();
    saver.set("q1", { value: "a" });
    await settle();
    saver.stop();
    await settle();
    expect(saver.getView().pending).toBe(1);
    await vi.advanceTimersByTimeAsync(RETRY_MS);
    expect(saver.getView().pending).toBe(0);
    expect(vi.getTimerCount()).toBe(0);
  });

  it("uraian ditunda sampai berhenti mengetik; sendNow mengirim lebih awal", async () => {
    const { calls, save } = manual();
    const saver = new AnswerSaver({ save, sync: vi.fn() });
    saver.set("q1", { value: "k" }, 1_000);
    await vi.advanceTimersByTimeAsync(900);
    saver.set("q1", { value: "ka" }, 1_000);
    await vi.advanceTimersByTimeAsync(900);
    expect(calls).toHaveLength(0);
    await vi.advanceTimersByTimeAsync(100);
    expect(calls[0]?.draft.value).toBe("ka");
    saver.set("q2", { value: "x" }, 1_000);
    saver.sendNow("q2");
    expect(calls[1]?.draft.value).toBe("x");
    await vi.advanceTimersByTimeAsync(2_000);
    expect(calls).toHaveLength(2);
  });

  it("time_over dan status lain menghentikan antrean; isi yang ditolak tidak diulang", async () => {
    for (const [error, stopped] of [
      [fail(409, "time_over"), { reason: "time_over" }],
      [
        fail(409, "invalid_transition", { status: "diblokir" }),
        { reason: "not_running", status: "diblokir" },
      ],
      [fail(404, "not_found", { entity: "exam" }), { reason: "not_running", status: null }],
      [fail(401, "session_revoked"), { reason: "signed_out" }],
      [new SignedOut(), { reason: "signed_out" }],
    ] as const) {
      const save = vi.fn().mockRejectedValue(error);
      const saver = new AnswerSaver({ save, sync: vi.fn() });
      saver.set("q1", { value: "a" });
      await settle();
      expect(saver.getView().stopped).toEqual(stopped);
      saver.set("q1", { value: "b" });
      expect(save).toHaveBeenCalledTimes(1);
    }

    const save = vi.fn().mockRejectedValue(fail(422, "validation_failed"));
    const sync = vi.fn();
    const saver = new AnswerSaver({ save, sync });
    saver.set("q1", { value: "a" });
    await settle();
    expect(saver.getView()).toMatchObject({ pending: 0, failing: false, stopped: null });
    expect(saver.answer("q1").rejected).toBe(true);
    saver.flush();
    expect(sync).not.toHaveBeenCalled();
  });

  it("drain menunggu kiriman berjalan dan yang ditunda; gagal → false", async () => {
    const { calls, save } = manual();
    const sync = vi.fn(async (drafts: AnswerDraft[]) => accept(drafts));
    const saver = new AnswerSaver({ save, sync });
    saver.set("q1", { value: "a" });
    saver.set("q1", { value: "b" });
    saver.set("q2", { value: "esai" }, 1_000);
    const drained = saver.drain();
    await settle();
    expect(sync.mock.calls[0]?.[0].map((d) => d.value)).toEqual(["esai"]);
    calls[0]?.ok();
    await settle();
    calls[1]?.ok();
    await expect(drained).resolves.toBe(true);

    saver.set("q1", { value: "c" });
    const failed = saver.drain();
    calls[2]?.no(new TypeError("offline"));
    await expect(failed).resolves.toBe(false);
  });

  it("kiriman massal dibagi menurut jumlah dan ukuran", () => {
    const draft = (value: string): AnswerDraft => ({ question_id: "q", value, version: 1 });
    expect(batches(Array.from({ length: 450 }, () => draft("a"))).map((b) => b.length)).toEqual([
      SYNC_MAX,
      SYNC_MAX,
      50,
    ]);
    const big = batches(Array.from({ length: 20 }, () => draft("あ".repeat(50_000))));
    expect(big.length).toBeGreaterThan(1);
    expect(big.flat()).toHaveLength(20);
  });
});
