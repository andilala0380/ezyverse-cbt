import { afterEach, describe, expect, it, vi } from "vitest";

import { exitFullscreen, holdWakeLock, releaseWakeLock } from "./screen";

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
