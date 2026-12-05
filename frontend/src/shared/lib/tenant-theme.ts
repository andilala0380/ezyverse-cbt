// Warna aksen tenant (FE §6, PRD SET-07): skala `--color-accent-*` dihitung dari satu warna
// `#rrggbb` dan hanya diterapkan bila teks putih di atas aksen memenuhi kontras WCAG AA (4.5:1);
// bila tidak, aksen bawaan dari `styles/tokens.css` tetap dipakai.

type Rgb = [number, number, number];

export const ACCENT_STEPS = [50, 100, 200, 300, 400, 500, 600, 700, 800, 900, 950] as const;
export const MIN_CONTRAST = 4.5;

const WHITE: Rgb = [255, 255, 255];
const BLACK: Rgb = [0, 0, 0];
/** Porsi campuran putih (negatif = hitam) per langkah; 500 = warna tenant itu sendiri. */
const MIX: Record<(typeof ACCENT_STEPS)[number], number> = {
  50: 0.92,
  100: 0.85,
  200: 0.7,
  300: 0.5,
  400: 0.3,
  500: 0,
  600: -0.12,
  700: -0.25,
  800: -0.4,
  900: -0.55,
  950: -0.7,
};

export function parseHex(value: string): Rgb | null {
  const m = /^#([0-9a-f]{2})([0-9a-f]{2})([0-9a-f]{2})$/i.exec(value.trim());
  if (!m) return null;
  const [, r = "", g = "", b = ""] = m;
  return [parseInt(r, 16), parseInt(g, 16), parseInt(b, 16)];
}

function toHex([r, g, b]: Rgb): string {
  return `#${[r, g, b].map((c) => Math.round(c).toString(16).padStart(2, "0")).join("")}`;
}

function mix(a: Rgb, b: Rgb, weightOfB: number): Rgb {
  return [
    a[0] + (b[0] - a[0]) * weightOfB,
    a[1] + (b[1] - a[1]) * weightOfB,
    a[2] + (b[2] - a[2]) * weightOfB,
  ];
}

function luminance(rgb: Rgb): number {
  const [r, g, b] = rgb.map((c) => {
    const s = c / 255;
    return s <= 0.04045 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
  }) as Rgb;
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

/** Rasio kontras WCAG 2.x antara dua warna. */
export function contrastRatio(a: Rgb, b: Rgb): number {
  const [hi, lo] = [luminance(a), luminance(b)].sort((x, y) => y - x) as [number, number];
  return (hi + 0.05) / (lo + 0.05);
}

/** Skala aksen, atau `null` bila warna tidak sah atau kontrasnya di bawah AA. */
export function accentScale(value: string): Record<string, string> | null {
  const base = parseHex(value);
  if (!base || contrastRatio(base, WHITE) < MIN_CONTRAST) return null;
  return Object.fromEntries(
    ACCENT_STEPS.map((step) => {
      const w = MIX[step];
      const rgb = w >= 0 ? mix(base, WHITE, w) : mix(base, BLACK, -w);
      return [`--color-accent-${step}`, toHex(rgb)];
    }),
  );
}

/** Menerapkan aksen tenant ke `<html>`; `null`/tidak lolos = kembali ke aksen bawaan. */
export function applyTenantAccent(
  value: string | null | undefined,
  root: HTMLElement = document.documentElement,
): boolean {
  for (const step of ACCENT_STEPS) root.style.removeProperty(`--color-accent-${step}`);
  const scale = value ? accentScale(value) : null;
  if (!scale) return false;
  for (const [name, color] of Object.entries(scale)) root.style.setProperty(name, color);
  return true;
}
