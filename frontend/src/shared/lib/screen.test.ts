import { afterEach, describe, expect, it, vi } from "vitest";

import { mockWindow } from "../../test/window-focus";

import {
  enterFullscreen,
  exitFullscreen,
  holdWakeLock,
  releaseWakeLock,
  wantsFullscreen,
} from "./screen";

afterEach(() => {
  vi.unstubAllGlobals();
  Reflect.deleteProperty(document, "fullscreenElement");
  Reflect.deleteProperty(document, "exitFullscreen");
});

describe("screen", () => {
  it("wake lock yang ditahan dilepas sekali", async () => {
    const release = vi.fn(() => Promise.resolve());
    const request = vi.fn(() => Promise.resolve({ release }));
    vi.stubGlobal("navigator", { wakeLock: { request } });
    await holdWakeLock();
    await holdWakeLock();
    expect(request).toHaveBeenCalledTimes(1);
    await releaseWakeLock();
    await releaseWakeLock();
    expect(release).toHaveBeenCalledTimes(1);
  });

  it("wake lock yang dilepas browser saat halaman tersembunyi diminta lagi", async () => {
    const sentinel = { released: false, release: vi.fn(() => Promise.resolve()) };
    const request = vi.fn(() => Promise.resolve(sentinel));
    vi.stubGlobal("navigator", { wakeLock: { request } });
    await holdWakeLock();
    sentinel.released = true;
    await holdWakeLock();
    expect(request).toHaveBeenCalledTimes(2);
    await releaseWakeLock();
  });

  it("layar penuh tidak diminta di iPhone dan Safe Exam Browser (FE §11.7)", async () => {
    mockWindow({ fullscreen: false });
    expect(wantsFullscreen()).toBe(false);
    expect(await enterFullscreen()).toBe(false);
    mockWindow({ fullscreen: true });
    expect(await enterFullscreen()).toBe(true);
    vi.stubGlobal("navigator", { userAgent: "Mozilla/5.0 Chrome/120 SEB/3.7.0" });
    expect(wantsFullscreen()).toBe(false);
    vi.restoreAllMocks();
  });

  it("browser tanpa wake lock tidak galat", async () => {
    vi.stubGlobal("navigator", {});
    await holdWakeLock();
    await expect(releaseWakeLock()).resolves.toBeUndefined();
  });

  it("keluar layar penuh hanya bila sedang layar penuh", async () => {
    const exit = vi.fn(() => Promise.resolve());
    Object.defineProperty(document, "exitFullscreen", { value: exit, configurable: true });
    Object.defineProperty(document, "fullscreenElement", { value: null, configurable: true });
    await exitFullscreen();
    expect(exit).not.toHaveBeenCalled();
    Object.defineProperty(document, "fullscreenElement", {
      value: document.body,
      configurable: true,
    });
    await exitFullscreen();
    expect(exit).toHaveBeenCalledTimes(1);
  });
});
