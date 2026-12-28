import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import {
  exitFullscreenByUser,
  leaveTab,
  mockWindow,
  returnToTab,
  setWindow,
} from "../../../test/window-focus";

import { MERGE_MS, watchDepartures } from "./departures";

const found: string[] = [];
let stop: () => void;
const wait = (ms: number) => vi.advanceTimersByTime(ms);
const blur = () => window.dispatchEvent(new Event("blur"));

beforeEach(() => {
  vi.useFakeTimers();
  mockWindow({ fullscreen: true });
  found.length = 0;
  stop = watchDepartures((type) => found.push(type));
});
afterEach(() => {
  stop();
  vi.useRealTimers();
  vi.restoreAllMocks();
});

describe("satu kepergian = satu pelanggaran (AC-01; Q-152 a)", () => {
  it("pindah tab memicu blur dan visibilitychange, tercatat sekali sebagai tab_hidden", () => {
    leaveTab();
    expect(found).toEqual([]);
    wait(MERGE_MS);
    expect(found).toEqual(["tab_hidden"]);
  });

  it("selama pergi tidak bertambah; setelah kembali dihitung lagi", () => {
    leaveTab();
    wait(60_000);
    blur();
    wait(MERGE_MS);
    expect(found).toHaveLength(1);
    returnToTab();
    leaveTab();
    wait(MERGE_MS);
    expect(found).toEqual(["tab_hidden", "tab_hidden"]);
  });

  it("pergi sebentar lalu kembali tetap dihitung sekali", () => {
    leaveTab();
    returnToTab();
    wait(MERGE_MS);
    expect(found).toEqual(["tab_hidden"]);
  });

  it("jendela lain di depan → window_blur; keluar layar penuh → fullscreen_exit", () => {
    setWindow({ focused: false });
    blur();
    wait(MERGE_MS);
    returnToTab();
    exitFullscreenByUser();
    wait(MERGE_MS);
    expect(found).toEqual(["window_blur", "fullscreen_exit"]);
    // Halaman tetap berfokus setelah Esc: pindah tab sesudahnya kepergian baru.
    leaveTab();
    wait(MERGE_MS);
    expect(found).toHaveLength(3);
  });

  it("memuat ulang halaman tidak dihitung, juga bila dialog peringatannya dibatalkan", () => {
    window.dispatchEvent(new Event("beforeunload"));
    blur();
    setWindow({ focused: true });
    window.dispatchEvent(new Event("focus"));
    wait(MERGE_MS);
    expect(found).toEqual([]);
    leaveTab();
    window.dispatchEvent(new Event("pagehide"));
    wait(MERGE_MS);
    expect(found).toEqual([]);
  });

  it("berhenti: sinyal yang menunggu dibuang", () => {
    leaveTab();
    stop();
    wait(MERGE_MS);
    leaveTab();
    wait(MERGE_MS);
    expect(found).toEqual([]);
  });
});
