import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { leaveTab, mockWindow, setWindow } from "../../../test/window-focus";

import { FOCUS_POLL_MS, SPOOF_CHECK_MS, watchFocusIndicators } from "./focus-indicators";

const { findSpoofedApis } = vi.hoisted(() => ({ findSpoofedApis: vi.fn(() => [] as string[]) }));
vi.mock("./spoofing", () => ({ findSpoofedApis }));

const found: string[] = [];
let stop: () => void;
let frames: FrameRequestCallback[] = [];
let seen: Set<string>;
const watch = () => {
  stop = watchFocusIndicators((type) => found.push(type), seen);
};
const frame = (now: number) => frames.splice(0).forEach((run) => run(now));

beforeEach(() => {
  vi.useFakeTimers();
  mockWindow();
  found.length = 0;
  seen = new Set();
  frames = [];
  vi.stubGlobal("requestAnimationFrame", (run: FrameRequestCallback) => frames.push(run));
  vi.stubGlobal("cancelAnimationFrame", () => undefined);
  findSpoofedApis.mockReturnValue([]);
});
afterEach(() => {
  stop();
  vi.useRealTimers();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

describe("indikasi fokus (AC-04; Q-134 a)", () => {
  it("API palsu dilaporkan sekali per temuan dan diperiksa ulang tiap 30 detik", () => {
    findSpoofedApis.mockReturnValue(["document.hidden"]);
    watch();
    expect(found).toEqual(["focus_api_spoofed"]);
    vi.advanceTimersByTime(SPOOF_CHECK_MS);
    expect(found).toHaveLength(1);
    findSpoofedApis.mockReturnValue(["document.hidden", "document.hasFocus"]);
    vi.advanceTimersByTime(SPOOF_CHECK_MS);
    expect(found).toHaveLength(2);
  });

  it("deteksi yang dimulai ulang tidak melaporkan temuan yang sama lagi", () => {
    findSpoofedApis.mockReturnValue(["document.hidden"]);
    watch();
    stop();
    watch();
    expect(found).toEqual(["focus_api_spoofed"]);
  });

  it("fokus hilang tanpa blur dilaporkan sekali sampai fokus kembali", () => {
    watch();
    vi.advanceTimersByTime(FOCUS_POLL_MS);
    setWindow({ focused: false });
    vi.advanceTimersByTime(FOCUS_POLL_MS * 10);
    expect(found).toEqual(["focus_lost_without_blur"]);
    setWindow({ focused: true });
    vi.advanceTimersByTime(FOCUS_POLL_MS);
    setWindow({ focused: false });
    vi.advanceTimersByTime(FOCUS_POLL_MS * 2);
    expect(found).toHaveLength(2);
  });

  it("pergi dengan blur yang sah tidak dilaporkan, berapa pun lamanya", () => {
    watch();
    vi.advanceTimersByTime(FOCUS_POLL_MS);
    leaveTab();
    vi.advanceTimersByTime(FOCUS_POLL_MS * 60);
    expect(found).toEqual([]);
  });

  it("halaman tidak dirender lebih dari 5 detik", () => {
    watch();
    const start = performance.now();
    frame(start + 16);
    frame(start + 4_900);
    expect(found).toEqual([]);
    frame(start + 10_000);
    expect(found).toEqual(["render_stalled"]);
  });
});
