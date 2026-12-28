import { afterEach, describe, expect, it } from "vitest";

import { findSpoofedApis } from "./spoofing";

/** API jsdom ditulis dalam JavaScript, jadi sudah terhitung diganti. Yang diuji hanya temuan tambahan;
 * browser asli diuji di `e2e/anticheat.spec.ts`. */
const added = (before: string[]) => findSpoofedApis().filter((name) => !before.includes(name));

afterEach(() => {
  Reflect.deleteProperty(document, "addEventListener");
});

describe("API fokus yang diganti ekstensi (AC-04)", () => {
  it("diganti di objeknya langsung", () => {
    const before = findSpoofedApis();
    Object.defineProperty(document, "addEventListener", { configurable: true, value: () => null });
    expect(added(before)).toEqual(["document.addEventListener"]);
  });

  it("tidak meninggalkan iframe di halaman", () => {
    findSpoofedApis();
    expect(document.querySelector("iframe")).toBeNull();
  });
});
