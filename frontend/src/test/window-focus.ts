// Fokus dan visibilitas halaman untuk uji; jsdom tidak meniru keduanya.
import { vi } from "vitest";

const state = { focused: true, visible: true, fullscreen: null as Element | null };

export function setWindow(next: Partial<typeof state>): void {
  Object.assign(state, next);
}

/** Dipulihkan `vi.restoreAllMocks()`. `fullscreen` = apakah browser mendukung layar penuh. */
export function mockWindow({ fullscreen = false } = {}): void {
  setWindow({ focused: true, visible: true, fullscreen: null });
  vi.spyOn(document, "hasFocus").mockImplementation(() => state.focused);
  vi.spyOn(document, "visibilityState", "get").mockImplementation(() =>
    state.visible ? "visible" : "hidden",
  );
  for (const [target, name, value] of [
    [document, "fullscreenEnabled", () => fullscreen],
    [document, "fullscreenElement", () => state.fullscreen],
  ] as const) {
    Object.defineProperty(target, name, { configurable: true, get: value });
  }
  document.documentElement.requestFullscreen = vi.fn(() => {
    if (!fullscreen) return Promise.reject(new TypeError("ditolak"));
    state.fullscreen = document.documentElement;
    document.dispatchEvent(new Event("fullscreenchange"));
    return Promise.resolve();
  });
  document.exitFullscreen = vi.fn(() => {
    exitFullscreenByUser();
    return Promise.resolve();
  });
}

export function exitFullscreenByUser(): void {
  state.fullscreen = null;
  document.dispatchEvent(new Event("fullscreenchange"));
}

/** Pindah tab: `blur` lalu `visibilitychange`, seperti di Chrome. */
export function leaveTab(): void {
  setWindow({ focused: false });
  window.dispatchEvent(new Event("blur"));
  setWindow({ visible: false });
  document.dispatchEvent(new Event("visibilitychange"));
}

export function returnToTab(): void {
  setWindow({ visible: true });
  document.dispatchEvent(new Event("visibilitychange"));
  setWindow({ focused: true });
  window.dispatchEvent(new Event("focus"));
}
