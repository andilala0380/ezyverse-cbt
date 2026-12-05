import { describe, expect, it } from "vitest";

import {
  ACCENT_STEPS,
  accentScale,
  applyTenantAccent,
  contrastRatio,
  MIN_CONTRAST,
  parseHex,
} from "./tenant-theme";

describe("tenant-theme", () => {
  it("aksen bawaan TailAdmin lolos kontras AA terhadap putih", () => {
    const brand = parseHex("#465fff");
    expect(brand).not.toBeNull();
    expect(contrastRatio(brand ?? [0, 0, 0], [255, 255, 255])).toBeGreaterThanOrEqual(MIN_CONTRAST);
  });

  it("rasio kontras hitam-putih = 21", () => {
    expect(contrastRatio([0, 0, 0], [255, 255, 255])).toBeCloseTo(21, 5);
  });

  it("menolak warna tidak sah dan warna berkontras rendah", () => {
    expect(accentScale("red")).toBeNull();
    expect(accentScale("#12345")).toBeNull();
    expect(accentScale("#ffff00")).toBeNull();
  });

  it("membentuk skala lengkap dengan 500 = warna tenant", () => {
    const scale = accentScale("#0b6e4f");
    expect(scale).not.toBeNull();
    expect(Object.keys(scale ?? {})).toHaveLength(ACCENT_STEPS.length);
    expect(scale?.["--color-accent-500"]).toBe("#0b6e4f");
  });

  it("menerapkan lalu mengembalikan aksen bawaan", () => {
    const root = document.createElement("div");
    expect(applyTenantAccent("#0b6e4f", root)).toBe(true);
    expect(root.style.getPropertyValue("--color-accent-500")).toBe("#0b6e4f");
    expect(applyTenantAccent("#ffff00", root)).toBe(false);
    expect(root.style.getPropertyValue("--color-accent-500")).toBe("");
    expect(applyTenantAccent(null, root)).toBe(false);
  });
});
