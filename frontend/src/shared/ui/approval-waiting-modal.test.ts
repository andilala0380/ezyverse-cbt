import { describe, expect, it } from "vitest";

import { formatElapsed } from "./approval-waiting-modal";

describe("formatElapsed", () => {
  it("mm:ss, jam bila lebih dari satu jam, tidak negatif", () => {
    expect(formatElapsed(0)).toBe("00:00");
    expect(formatElapsed(65_900)).toBe("01:05");
    expect(formatElapsed(3_725_000)).toBe("1:02:05");
    expect(formatElapsed(-5_000)).toBe("00:00");
  });
});
