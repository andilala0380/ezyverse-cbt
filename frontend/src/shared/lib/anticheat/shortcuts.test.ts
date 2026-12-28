import { afterEach, beforeEach, describe, expect, it } from "vitest";

import { blockShortcuts } from "./shortcuts";

let stop: () => void;
beforeEach(() => {
  stop = blockShortcuts();
});
afterEach(() => stop());

/** `true` bila tindakan bawaan browser ditahan. */
const blocked = (event: Event) => !document.body.dispatchEvent(event);
const key = (name: string, init: KeyboardEventInit = {}) =>
  blocked(new KeyboardEvent("keydown", { key: name, bubbles: true, cancelable: true, ...init }));

describe("pintasan terlarang (Q-152 a)", () => {
  it("menahan alat pengembang, cetak, simpan, dan lihat sumber", () => {
    expect(key("F12")).toBe(true);
    for (const name of ["I", "J", "C"])
      expect(key(name, { ctrlKey: true, shiftKey: true })).toBe(true);
    for (const name of ["p", "s", "u"]) expect(key(name, { ctrlKey: true })).toBe(true);
    expect(key("i", { metaKey: true, altKey: true })).toBe(true);
  });

  it("menahan salin, potong, tempel, dan klik kanan", () => {
    for (const name of ["copy", "cut", "paste", "contextmenu"]) {
      expect(blocked(new Event(name, { bubbles: true, cancelable: true }))).toBe(true);
    }
  });

  it("mengetik, navigasi soal, batalkan, dan zoom tidak ditahan", () => {
    for (const name of ["a", "p", "ArrowLeft", "Enter"]) expect(key(name)).toBe(false);
    for (const name of ["z", "a", "+", "-", "0"]) expect(key(name, { ctrlKey: true })).toBe(false);
  });

  it("setelah berhenti, semuanya kembali normal", () => {
    stop();
    expect(key("F12")).toBe(false);
    expect(blocked(new Event("paste", { bubbles: true, cancelable: true }))).toBe(false);
  });
});
