import "fake-indexeddb/auto";

import Dexie from "dexie";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { useSession } from "@/shared/lib/session";

import { signIn } from "../../../test/session";

import { WAIT_MS } from "./in-time";

import {
  dropWarningAck,
  hasLocalExam,
  openLocalExam,
  pendingWarningAcks,
  queueWarningAck,
  tidyLocalExams,
} from ".";

const answer = { question: "q1", value: "a", doubtful: true, version: 3 };

async function open(participant = "p1", exam = "e1") {
  const local = await openLocalExam(participant, exam);
  if (!local) throw new Error("penyimpanan tidak tersedia");
  return local;
}

beforeEach(() => signIn("siswa-a"));
afterEach(async () => {
  vi.restoreAllMocks();
  useSession.getState().clear();
  for (const name of await Dexie.getDatabaseNames()) await Dexie.delete(name);
});

describe("database ujian di perangkat (FE §11.3; Q-150 a)", () => {
  it("jawaban tertunda dan submit bertahan saat dibuka lagi; yang tersimpan di server tidak", async () => {
    const local = await open();
    expect(local).toMatchObject({ pending: [], submitKey: null });
    await local.save({ ...answer, synced: false });
    await local.save({ ...answer, question: "q2", synced: false });
    await local.save({ ...answer, question: "q2", synced: true });
    await local.queueSubmit("kunci");
    expect(await open()).toMatchObject({ pending: [answer], submitKey: "kunci" });
    await local.cancelSubmit();
    expect((await open()).submitKey).toBeNull();
  });

  it("laporan anti-cheat bertahan berurutan dan terpisah dari submit", async () => {
    const report = (id: string) =>
      ({ id, kind: "violation", type: "tab_hidden", occurredAt: "2026-12-28T01:00:00Z" }) as const;
    const local = await open();
    await local.queueReport(report("r2"));
    await local.queueReport(report("r1"));
    await local.queueReport({ ...report("r3"), kind: "indicator", type: "render_stalled" });
    expect(await tidyLocalExams(() => false)).toEqual([]);
    await local.queueSubmit("kunci");
    await local.dropReport("r3");
    const again = await open();
    expect(again.reports.map(({ id }) => id).sort()).toEqual(["r1", "r2"]);
    expect(again.submitKey).toBe("kunci");
    await again.cancelSubmit();
    expect((await open()).reports).toHaveLength(2);
  });

  it("konfirmasi teguran bertahan sampai dikirim, terpisah dari submit dan laporan (ADR-0028)", async () => {
    const ack = { id: "w1", examId: "e1" };
    await queueWarningAck(ack);
    // Tanpa ujian di perangkat ini tidak ada yang dicatat, dan database tidak dibuat.
    expect(await Dexie.getDatabaseNames()).toEqual([]);
    await open();
    await queueWarningAck(ack);
    await queueWarningAck(ack);
    expect(await pendingWarningAcks()).toEqual([ack]);
    expect(await tidyLocalExams(() => false)).toEqual([]);
    expect(await open()).toMatchObject({ reports: [], submitKey: null });
    await dropWarningAck("w1");
    expect(await pendingWarningAcks()).toEqual([]);
    await tidyLocalExams(() => true);
    await dropWarningAck("w1");
    expect(await Dexie.getDatabaseNames()).toEqual([]);
  });

  it("terpisah per siswa", async () => {
    await (await open()).save({ ...answer, synced: false });
    signIn("siswa-b");
    expect((await open()).pending).toEqual([]);
    expect((await Dexie.getDatabaseNames()).sort()).toEqual([
      "ezcbt-exam-tenant-a-siswa-a",
      "ezcbt-exam-tenant-a-siswa-b",
    ]);
  });

  it("dihapus per ujian; database ikut hilang setelah ujian terakhir", async () => {
    const first = await open("p1", "e1");
    const second = await open("p2", "e2");
    await first.save({ ...answer, synced: false });
    await second.save({ ...answer, synced: false });
    await first.clear();
    expect((await open("p2", "e2")).pending).toEqual([answer]);
    expect(await hasLocalExam()).toBe(true);
    await second.clear();
    expect(await Dexie.getDatabaseNames()).toEqual([]);
    expect(await hasLocalExam()).toBe(false);
  });

  it("ujian yang sudah berakhir dibuang; submit yang menunggu dilaporkan", async () => {
    await (await open("p1", "e1")).queueSubmit("k1");
    await (await open("p2", "e2")).queueSubmit("k2");
    await open("p3", "e3");
    expect(await tidyLocalExams((exam) => exam === "e1")).toEqual(["e2"]);
    expect((await open("p1", "e1")).submitKey).toBeNull();
    expect((await open("p2", "e2")).submitKey).toBe("k2");
  });

  it("dibuka selagi ujian lain dibersihkan: jawaban tetap dapat disimpan", async () => {
    await open("p1", "e1");
    const [, local] = await Promise.all([
      tidyLocalExams((exam) => exam === "e1"),
      open("p2", "e2"),
    ]);
    await local.save({ ...answer, synced: false });
    expect((await open("p2", "e2")).pending).toEqual([answer]);
  });

  it("tidak membuat database hanya karena diperiksa", async () => {
    expect(await tidyLocalExams(() => true)).toEqual([]);
    expect(await hasLocalExam()).toBe(false);
    expect(await Dexie.getDatabaseNames()).toEqual([]);
  });

  it("penyimpanan menggantung: ujian tetap terbuka tanpa penyimpanan", async () => {
    const hang = vi
      .spyOn(Dexie.prototype, "open")
      .mockImplementation(() => new Dexie.Promise(() => undefined));
    const started = Date.now();
    expect(await openLocalExam("p1", "e1")).toBeNull();
    expect(Date.now() - started).toBeLessThan(WAIT_MS + 1_000);
    hang.mockRestore();
    // Yang berikutnya tidak ikut tertahan.
    expect((await open()).pending).toEqual([]);
  });

  it("penulisan menggantung: gagal, tidak menahan kiriman", async () => {
    const local = await open();
    const hang = vi
      .spyOn(IDBObjectStore.prototype, "put")
      .mockImplementation(() => ({}) as IDBRequest<IDBValidKey>);
    await expect(local.save({ ...answer, synced: false })).rejects.toThrow("tidak menjawab");
    hang.mockRestore();
  });

  it("penyimpanan diblokir atau tanpa sesi: tidak gagal", async () => {
    vi.spyOn(Dexie.prototype, "open").mockImplementation(() =>
      Dexie.Promise.reject(new Error("diblokir")),
    );
    expect(await openLocalExam("p1", "e1")).toBeNull();
    vi.restoreAllMocks();
    useSession.getState().clear();
    expect(await openLocalExam("p1", "e1")).toBeNull();
    expect(await hasLocalExam()).toBe(false);
  });
});
