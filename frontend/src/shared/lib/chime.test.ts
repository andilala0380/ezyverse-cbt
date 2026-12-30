import { afterEach, describe, expect, it, vi } from "vitest";

import { playChime } from "./chime";

afterEach(() => vi.unstubAllGlobals());

describe("bunyi peringatan (STU-11)", () => {
  it("diulang dengan jeda, lalu konteks suaranya ditutup", () => {
    const starts: number[] = [];
    const tones: { onended?: () => void }[] = [];
    const close = vi.fn(async () => undefined);
    const param = () => ({ setValueAtTime: vi.fn(), exponentialRampToValueAtTime: vi.fn() });
    vi.stubGlobal(
      "AudioContext",
      class {
        currentTime = 0;
        destination = {};
        close = close;
        createOscillator() {
          const tone: { onended?: () => void } & Record<string, unknown> = {
            frequency: param(),
            connect: (next: unknown) => next,
            start: (at: number) => starts.push(at),
            stop: vi.fn(),
          };
          tones.push(tone);
          return tone;
        }
        createGain() {
          return { gain: param(), connect: vi.fn() };
        }
      },
    );
    playChime(2);
    expect(starts).toEqual([0, 0.5]);
    expect(close).not.toHaveBeenCalled();
    tones.at(-1)?.onended?.();
    expect(close).toHaveBeenCalledOnce();
  });

  it("browser tanpa dukungan suara tidak menggagalkan halaman", () => {
    vi.stubGlobal("AudioContext", undefined);
    expect(() => playChime()).not.toThrow();
  });
});
