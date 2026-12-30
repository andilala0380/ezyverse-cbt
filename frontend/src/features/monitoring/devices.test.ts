import { afterEach, describe, expect, it, vi } from "vitest";

import { coalesced, isStale, rejectSchema, searchRequests } from "./devices";
import { sampleRequest } from "./test-utils";

afterEach(() => vi.useRealTimers());

describe("permintaan perangkat (PRD PRC-09)", () => {
  it("baru dianggap lama setelah lebih dari 15 menit", () => {
    const request = sampleRequest({ requested_at: "2026-12-29T01:00:00Z" });
    const at = (time: string) => Date.parse(`2026-12-29T${time}Z`);
    expect(isStale(request, at("01:15:00"))).toBe(false);
    expect(isStale(request, at("01:15:01"))).toBe(true);
  });

  it("dicari menurut nama, NISN, kelas, dan perangkat", () => {
    const rows = [
      sampleRequest(),
      sampleRequest({ id: "r2", student_name: "Budi", nisn: "0099", device_label: null }),
    ];
    const found = (text: string) => searchRequests(rows, text).map((row) => row.id);
    expect(found(" ")).toEqual(["r1", "r2"]);
    expect([found("LESTARI"), found("0099"), found("android")]).toEqual([["r1"], ["r2"], ["r1"]]);
    expect(found("x-1")).toEqual(["r1", "r2"]);
  });

  it("alasan dihitung per karakter setelah dipangkas", () => {
    const valid = (reason: string) => rejectSchema.safeParse({ reason }).success;
    expect(valid("")).toBe(true);
    expect(valid(` ${"😀".repeat(200)} `)).toBe(true);
    expect(valid("a".repeat(201))).toBe(false);
  });

  it("pemuatan yang beruntun digabung tanpa melewatkan yang terakhir", async () => {
    vi.useFakeTimers();
    const finish: (() => void)[] = [];
    const run = vi.fn(() => new Promise<void>((resolve) => finish.push(resolve)));
    const reload = coalesced(run, 1_000);
    reload();
    for (let n = 0; n < 200; n++) reload();
    expect(run).toHaveBeenCalledTimes(1);
    // Server lebih lambat dari jedanya: tidak tumpang tindih.
    await vi.advanceTimersByTimeAsync(5_000);
    expect(run).toHaveBeenCalledTimes(1);
    finish[0]?.();
    await vi.advanceTimersByTimeAsync(0);
    expect(run).toHaveBeenCalledTimes(2);
    finish[1]?.();
    await vi.advanceTimersByTimeAsync(5_000);
    expect(run).toHaveBeenCalledTimes(2);
    reload();
    expect(run).toHaveBeenCalledTimes(3);
  });
});
