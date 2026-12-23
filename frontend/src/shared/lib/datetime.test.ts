import { describe, expect, it } from "vitest";

import { formatDateTime, formatTime } from "./datetime";
import { serverNow, serverOffset } from "./server-clock";

describe("datetime", () => {
  it("memakai zona waktu tenant, bukan zona perangkat", () => {
    const iso = "2026-12-23T01:00:00Z";
    expect(formatTime(iso, "Asia/Jakarta", "id")).toBe("08.00");
    expect(formatTime(iso, "Asia/Jayapura", "id")).toBe("10.00");
    expect(formatDateTime(iso, "Asia/Makassar", "id")).toContain("09.00");
    expect(formatDateTime(iso, "Asia/Makassar", "en")).toContain("09:00");
  });
});

describe("server-clock", () => {
  it("offset dari server_now dan waktu server sekarang", () => {
    const device = Date.parse("2026-12-23T01:00:00Z");
    const offset = serverOffset("2026-12-23T01:00:30Z", device);
    expect(offset).toBe(30_000);
    expect(serverNow(offset, device + 1_000)).toBe(device + 31_000);
    expect(serverOffset("bukan waktu", device)).toBe(0);
  });
});
