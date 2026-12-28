import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { ApiError } from "@/shared/lib/api-client";
import type { LocalReport } from "@/shared/lib/offline";

import { RETRY_MS } from "./answer-saver";
import { type ReportApi, ReportQueue } from "./report-queue";

const AT = new Date("2026-12-28T01:00:00Z");
const calls: string[] = [];
const receipt = (strikes: number, status = "berlangsung") => ({
  recorded: true,
  strikes,
  strike_limit: 5,
  status,
});
const fail = (status: number, code: string, details = {}, retryAfter: number | null = null) =>
  new ApiError(status, { code, message: "", details } as never, retryAfter);

const answersFirst = vi.fn(async () => void calls.push("jawaban"));
const violation = vi.fn(async (report: LocalReport) => {
  calls.push(report.type);
  return receipt(calls.length);
});
const indicator = vi.fn<ReportApi["indicator"]>(async () => ({ recorded: true, count: 1 }));

/** Penyimpanan perangkat di memori. */
function device(reports: LocalReport[] = []) {
  const rows = new Map(reports.map((report) => [report.id, report]));
  return {
    rows,
    reports,
    queueReport: async (report: LocalReport) => void rows.set(report.id, report),
    dropReport: async (id: string) => void rows.delete(id),
  };
}

let queue: ReportQueue;
function open(local: ReturnType<typeof device> | null) {
  queue = new ReportQueue({ answersFirst, violation, indicator }, local);
  queue.start();
  return queue;
}
const tick = (ms = 0) => vi.advanceTimersByTimeAsync(ms);

beforeEach(() => {
  vi.useFakeTimers();
  calls.length = 0;
});
afterEach(() => {
  queue.stop();
  vi.useRealTimers();
  vi.clearAllMocks();
  violation.mockImplementation(async (report) => {
    calls.push(report.type);
    return receipt(calls.length);
  });
  indicator.mockImplementation(async () => ({ recorded: true, count: 1 }));
});

describe("antrean laporan anti-cheat (FE §11.5; Q-134 a, Q-152 a)", () => {
  it("ditulis ke perangkat, jawaban dikirim lebih dulu, hitungan dari server", async () => {
    const local = device();
    open(local);
    const id = queue.add("violation", "tab_hidden", AT);
    expect(local.rows.get(id)).toEqual({
      id,
      kind: "violation",
      type: "tab_hidden",
      occurredAt: AT.toISOString(),
    });
    await tick();
    expect(calls).toEqual(["jawaban", "tab_hidden"]);
    expect(queue.getView().strikes).toEqual({ id, count: 2, limit: 5 });
    expect(local.rows.size).toBe(0);
  });

  it("offline: tetap di perangkat, lalu dikirim berurutan dengan ID yang sama saat pulih", async () => {
    const local = device();
    open(local);
    violation.mockRejectedValue(new TypeError("offline"));
    const ids = [
      queue.add("violation", "tab_hidden", AT),
      queue.add("violation", "window_blur", AT),
    ];
    await tick(RETRY_MS * 3);
    expect([...local.rows.keys()]).toEqual(ids);
    violation.mockClear();
    violation.mockResolvedValue(receipt(1));
    window.dispatchEvent(new Event("online"));
    await tick();
    expect(violation.mock.calls.map(([report]) => report.id)).toEqual(ids);
    expect(local.rows.size).toBe(0);
  });

  it("dibuka lagi setelah halaman dimuat ulang: sisa laporan dikirim", async () => {
    const report = { id: "r1", kind: "violation", type: "window_blur", occurredAt: "x" } as const;
    const local = device([report]);
    open(local);
    await tick();
    expect(violation).toHaveBeenCalledWith(report);
    expect(local.rows.size).toBe(0);
  });

  it("mencapai batas: berhenti, dan sisa laporan dibuang agar tidak menjadi strike baru", async () => {
    const local = device();
    open(local);
    violation.mockResolvedValue(receipt(5, "diblokir"));
    queue.add("violation", "tab_hidden", AT);
    queue.add("violation", "window_blur", AT);
    await tick();
    expect(violation).toHaveBeenCalledTimes(1);
    expect(queue.getView().stopped).toEqual({ status: "diblokir" });
    expect(local.rows.size).toBe(0);
    queue.add("violation", "window_blur", AT);
    await tick();
    expect(violation).toHaveBeenCalledTimes(1);
  });

  it("409: status dari server; peserta tidak lagi mengerjakan", async () => {
    open(device());
    violation.mockRejectedValue(fail(409, "invalid_transition", { status: "selesai" }));
    queue.add("violation", "tab_hidden", AT);
    await tick();
    expect(queue.getView().stopped).toEqual({ status: "selesai" });
  });

  it("429: diulang setelah Retry-After", async () => {
    open(device());
    violation.mockRejectedValueOnce(fail(429, "quota_exceeded", {}, 40));
    queue.add("violation", "tab_hidden", AT);
    await tick(39_000);
    expect(violation).toHaveBeenCalledTimes(1);
    await tick(1_000);
    expect(violation).toHaveBeenCalledTimes(2);
    expect(queue.getView().stopped).toBeNull();
  });

  it("ditolak karena isinya tidak sah: dibuang, yang berikutnya tetap dikirim", async () => {
    const local = device();
    open(local);
    violation.mockRejectedValueOnce(fail(422, "validation_failed"));
    queue.add("violation", "tab_hidden", AT);
    queue.add("violation", "window_blur", AT);
    await tick();
    expect(calls).toContain("window_blur");
    expect(local.rows.size).toBe(0);
  });

  it("indikasi bukan strike, dan berhenti setelah 100", async () => {
    open(device());
    indicator.mockResolvedValue({ recorded: true, count: 100 });
    queue.add("indicator", "render_stalled", AT);
    await tick();
    queue.add("indicator", "render_stalled", AT);
    await tick();
    expect(indicator).toHaveBeenCalledTimes(1);
    expect(answersFirst).not.toHaveBeenCalled();
    expect(queue.getView().strikes).toBeNull();
  });

  it("tanpa penyimpanan perangkat tetap terkirim; jawaban gagal tidak menghalangi", async () => {
    open(null);
    answersFirst.mockResolvedValueOnce(undefined);
    queue.add("violation", "tab_hidden", AT);
    await tick();
    expect(violation).toHaveBeenCalledTimes(1);
  });

  it("drain mencoba sekali dan tidak menggantung saat offline", async () => {
    open(device());
    violation.mockRejectedValue(new TypeError("offline"));
    queue.add("violation", "tab_hidden", AT);
    await tick();
    const done = vi.fn();
    void queue.drain().then(done);
    await tick();
    expect(done).toHaveBeenCalled();
  });
});
