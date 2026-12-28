// Indikasi fokus untuk pengawas, bukan strike (AC-04; Q-134 a). Porting v1.6 (`useFocusIndicators.ts`,
// commit bddbeec) dengan satu perbaikan: v1.6 juga melaporkan "hilang tanpa blur" untuk setiap `blur`
// biasa yang berlangsung lebih dari 3 detik.
import { findSpoofedApis } from "./spoofing";

export type IndicatorType = "focus_api_spoofed" | "focus_lost_without_blur" | "render_stalled";

/** Ekstensi dapat dimuat belakangan, jadi diperiksa ulang (AC-04). */
export const SPOOF_CHECK_MS = 30_000;
/** Halaman yang tidak dirender selama ini tidak terlihat oleh siswa (AC-04). */
export const RENDER_GAP_MS = 5_000;
export const FOCUS_POLL_MS = 1_000;

/**
 * `onIndicator` dipanggil sekali per temuan API palsu, sekali per kehilangan fokus tanpa `blur`, dan
 * setiap kali halaman berhenti dirender. `seen` menyimpan temuan yang sudah dilaporkan, supaya deteksi
 * yang dimulai ulang tidak melaporkannya lagi. Hasilnya fungsi untuk berhenti.
 */
export function watchFocusIndicators(
  onIndicator: (type: IndicatorType, occurredAt: Date) => void,
  seen: Set<string>,
): () => void {
  const report = (type: IndicatorType) => onIndicator(type, new Date());

  const checkSpoofing = () => {
    const found = findSpoofedApis().filter((name) => !seen.has(name));
    if (found.length === 0) return;
    for (const name of found) seen.add(name);
    report("focus_api_spoofed");
  };
  checkSpoofing();
  const spoofTimer = setInterval(checkSpoofing, SPOOF_CHECK_MS);

  // Fokus hilang, tetapi tidak ada `blur` sejak halaman terakhir terlihat berfokus.
  let explained = true;
  let missed = 0;
  const onBlur = () => {
    explained = true;
  };
  const focusTimer = setInterval(() => {
    if (document.hasFocus()) {
      explained = false;
      missed = 0;
      return;
    }
    missed += 1;
    // Pemeriksaan kedua: `blur` yang sah dapat tiba sesaat setelah fokusnya hilang.
    if (missed === 2 && !explained) report("focus_lost_without_blur");
  }, FOCUS_POLL_MS);
  window.addEventListener("blur", onBlur);

  // Browser sendiri yang menghentikan frame, sehingga ekstensi tidak dapat memalsukannya.
  let last = performance.now();
  let frame = requestAnimationFrame(function next(now) {
    if (now - last > RENDER_GAP_MS) report("render_stalled");
    last = now;
    frame = requestAnimationFrame(next);
  });

  return () => {
    clearInterval(spoofTimer);
    clearInterval(focusTimer);
    window.removeEventListener("blur", onBlur);
    cancelAnimationFrame(frame);
  };
}
