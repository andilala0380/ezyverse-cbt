import { afterEach, expect, it, vi } from "vitest";

import { coalesced } from "./coalesced";

afterEach(() => vi.useRealTimers());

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
