// Simbol dari menu Sisipkan → Simbol Word (`<w:sym>`). Font *Symbol* memakai kode sendiri; yang umum
// di soal dipetakan ke Unicode. Simbol lain dilaporkan, tidak dihilangkan diam-diam (Q-155 opsi a).
const SYMBOL_FONT: Record<number, string> = {
  0x22: "∀",
  0x24: "∃",
  0x27: "∋",
  0x2d: "−",
  0x40: "≅",
  0x5c: "∴",
  0x5e: "⊥",
  0xa3: "≤",
  0xa5: "∞",
  0xab: "↔",
  0xac: "←",
  0xad: "↑",
  0xae: "→",
  0xaf: "↓",
  0xb0: "°",
  0xb1: "±",
  0xb3: "≥",
  0xb4: "×",
  0xb5: "∝",
  0xb6: "∂",
  0xb7: "•",
  0xb8: "÷",
  0xb9: "≠",
  0xba: "≡",
  0xbb: "≈",
  0xbc: "…",
  0xc6: "∅",
  0xc7: "∩",
  0xc8: "∪",
  0xc9: "⊃",
  0xca: "⊇",
  0xcb: "⊄",
  0xcc: "⊂",
  0xcd: "⊆",
  0xce: "∈",
  0xcf: "∉",
  0xd0: "∠",
  0xd1: "∇",
  0xd5: "∏",
  0xd6: "√",
  0xd7: "⋅",
  0xd8: "¬",
  0xd9: "∧",
  0xda: "∨",
  0xdb: "⇔",
  0xdc: "⇐",
  0xde: "⇒",
  0xe5: "∑",
  0xf2: "∫",
};
const LETTERS = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";
const GREEK = "ΑΒΧΔΕΦΓΗΙϑΚΛΜΝΟΠΘΡΣΤΥςΩΞΨΖαβχδεφγηιϕκλμνοπθρστυϖωξψζ";

/** Huruf Unicode untuk simbol Word; `null` bila tidak dikenal. */
export function symbolChar(font: string, hex: string): string | null {
  const raw = Number.parseInt(hex, 16);
  if (Number.isNaN(raw)) return null;
  // Word menaruh font simbol di area privat F000–F0FF.
  const code = raw >= 0xf000 && raw <= 0xf0ff ? raw - 0xf000 : raw;
  if (/^symbol$/i.test(font)) {
    const letter = LETTERS.indexOf(String.fromCharCode(code));
    if (letter >= 0) return GREEK[letter] ?? null;
    if (SYMBOL_FONT[code]) return SYMBOL_FONT[code];
    return code >= 0x20 && code < 0x40 ? String.fromCharCode(code) : null;
  }
  if (/^(wingdings|webdings)/i.test(font) || (raw >= 0xe000 && raw <= 0xf8ff)) return null;
  return String.fromCodePoint(raw);
}
