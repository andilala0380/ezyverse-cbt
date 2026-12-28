// Pintasan keyboard halaman pengerjaan (Q-149 a, sama dengan v1.6): ← dan → pindah soal, A–E memilih
// opsi. Tidak aktif saat mengetik, memilih dari daftar, memutar media, atau menggulir rumus panjang.

/** Elemen yang memakai sendiri tombol panah atau huruf. Kotak pilih opsi tidak termasuk. */
const OWN_KEYS = [
  "textarea",
  "select",
  "audio",
  "video",
  "input:not([type=radio]):not([type=checkbox])",
  "[contenteditable=true]",
  ".katex-display",
].join(",");

export type Shortcut = { kind: "previous" } | { kind: "next" } | { kind: "letter"; key: string };

export function shortcutOf(event: KeyboardEvent): Shortcut | null {
  if (event.defaultPrevented || event.ctrlKey || event.altKey || event.metaKey) return null;
  if (event.target instanceof Element && event.target.closest(OWN_KEYS)) return null;
  if (event.key === "ArrowLeft") return { kind: "previous" };
  if (event.key === "ArrowRight") return { kind: "next" };
  return /^[a-e]$/i.test(event.key) ? { kind: "letter", key: event.key } : null;
}
