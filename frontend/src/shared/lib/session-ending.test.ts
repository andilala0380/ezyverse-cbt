import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { finishSessionTasks, onSessionEnding } from "./session-ending";

beforeEach(() => vi.useFakeTimers());
afterEach(() => vi.useRealTimers());

describe("pekerjaan terakhir sebelum sesi ditutup (STU-06; FE §8)", () => {
  it("menunggu semua pekerjaan, juga yang gagal, paling lama 3 detik", async () => {
    const done = vi.fn();
    const release = [
      onSessionEnding(() => Promise.reject(new Error("offline"))),
      onSessionEnding(() => new Promise((resolve) => setTimeout(resolve, 1_000))),
    ];
    void finishSessionTasks().then(done);
    await vi.advanceTimersByTimeAsync(999);
    expect(done).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(1);
    expect(done).toHaveBeenCalledTimes(1);

    release.push(onSessionEnding(() => new Promise(() => undefined)));
    void finishSessionTasks().then(done);
    await vi.advanceTimersByTimeAsync(2_999);
    expect(done).toHaveBeenCalledTimes(1);
    await vi.advanceTimersByTimeAsync(1);
    expect(done).toHaveBeenCalledTimes(2);

    for (const stop of release) stop();
    void finishSessionTasks().then(done);
    await vi.advanceTimersByTimeAsync(0);
    expect(done).toHaveBeenCalledTimes(3);
    expect(vi.getTimerCount()).toBe(0);
  });
});
