import { describe, expect, it } from "vitest";

import { formatDateTime, formatTime, fromZonedInput, toZonedInput } from "./datetime";
import { serverNow, serverOffset } from "./server-clock";

describe("isian jadwal di zona tenant (FE §14)", () => {
  it("datetime-local dibaca sebagai jam dinding tenant dan dikirim RFC 3339 beroffset", () => {
    expect(fromZonedInput("2026-12-24T08:00", "Asia/Jakarta")).toBe("2026-12-24T08:00:00+07:00");
    expect(fromZonedInput("2026-12-24T08:00", "Asia/Makassar")).toBe("2026-12-24T08:00:00+08:00");
    expect(fromZonedInput("2026-12-24T08:00", "UTC")).toBe("2026-12-24T08:00:00+00:00");
    expect(fromZonedInput("2026-12-24", "Asia/Jakarta")).toBeNull();
    expect(fromZonedInput("", "Asia/Jakarta")).toBeNull();
  });

  it("waktu server ditampilkan di isian menurut zona tenant, termasuk pergantian hari", () => {
    expect(toZonedInput("2026-12-24T01:00:00Z", "Asia/Jakarta")).toBe("2026-12-24T08:00");
    expect(toZonedInput("2026-12-24T20:30:00Z", "Asia/Jayapura")).toBe("2026-12-25T05:30");
    expect(toZonedInput("2026-12-24T08:00:00+07:00", "Asia/Jakarta")).toBe("2026-12-24T08:00");
    const local = "2027-01-01T00:15";
    const iso = fromZonedInput(local, "Asia/Makassar");
    expect(iso && toZonedInput(iso, "Asia/Makassar")).toBe(local);
  });
});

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
