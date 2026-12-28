// Ukuran tampilan soal (PRD STU-08; FE §11.6; Q-153 a), diporting dari `useQuestionZoom` v1.6 (commit
// bddbeec). Yang diskalakan hanya elemen `ref`, sehingga berfungsi walau browser ujian mematikan zoom
// bawaan. Bedanya dengan v1.6: Ctrl + scroll hanya ditahan di atas soal, dan cubitan touchpad, yang
// mengirim banyak event kecil, tidak melompat satu langkah per event.
import { useEffect, useEffectEvent, useState } from "react";

export const ZOOM_MIN = 50;
export const ZOOM_MAX = 300;
export const ZOOM_NORMAL = 100;
const STEP = 10;
/** Satu takik roda mouse mengirim sekitar 100 piksel. */
const WHEEL_STEP = 50;

const keyOf = (user: string) => `ezcbt_question_zoom_${user}`;
const clamp = (scale: number) => Math.min(ZOOM_MAX, Math.max(ZOOM_MIN, Math.round(scale)));

/** Pilihan siswa ini; bila belum ada, pilihan v1.6 di browser yang sama. */
function savedScale(user: string): number {
  try {
    for (const key of [keyOf(user), "cbt_exam_text_scale"]) {
      const saved = Number(localStorage.getItem(key));
      if (saved >= ZOOM_MIN && saved <= ZOOM_MAX) return saved;
    }
    const old = localStorage.getItem("cbt_exam_text_size");
    if (old === "sm") return 90;
    if (old === "lg") return 120;
  } catch {
    // Penyimpanan diblokir: ukuran normal.
  }
  return ZOOM_NORMAL;
}

export type QuestionZoom = {
  /** Persen. */
  scale: number;
  smaller: () => void;
  larger: () => void;
  reset: () => void;
};

const distance = ([a, b]: TouchList) =>
  a && b ? Math.hypot(a.clientX - b.clientX, a.clientY - b.clientY) : 0;

/** Hasil kedua dipasang sebagai `ref` elemen yang diskalakan dan menerima cubitan. */
export function useQuestionZoom(
  user: string,
): [zoom: QuestionZoom, attach: (element: HTMLElement | null) => void] {
  const [scale, setScale] = useState(() => savedScale(user));
  const [element, attach] = useState<HTMLElement | null>(null);

  function apply(next: number) {
    const value = clamp(next);
    setScale(value);
    try {
      localStorage.setItem(keyOf(user), String(value));
    } catch {
      // Tidak dapat disimpan: berlaku selama halaman ini terbuka.
    }
  }
  const smaller = () => apply(scale - STEP);
  const larger = () => apply(scale + STEP);
  const reset = () => apply(ZOOM_NORMAL);

  const onKey = useEffectEvent((event: KeyboardEvent) => {
    if (!(event.ctrlKey || event.metaKey) || event.altKey) return;
    if (event.key === "+" || event.key === "=") larger();
    else if (event.key === "-" || event.key === "_") smaller();
    else if (event.key === "0") reset();
    else return;
    event.preventDefault();
  });
  const step = useEffectEvent((up: boolean) => (up ? larger() : smaller()));
  const current = useEffectEvent(() => scale);
  const scaleTo = useEffectEvent((next: number) => apply(next));

  useEffect(() => {
    const listener = (event: KeyboardEvent) => onKey(event);
    window.addEventListener("keydown", listener);
    return () => window.removeEventListener("keydown", listener);
  }, []);

  useEffect(() => {
    if (!element) return;
    let scrolled = 0;
    // Browser melaporkan cubitan touchpad sebagai Ctrl + scroll.
    const onWheel = (event: WheelEvent) => {
      if (!event.ctrlKey) return;
      event.preventDefault();
      scrolled += event.deltaMode === WheelEvent.DOM_DELTA_PIXEL ? event.deltaY : event.deltaY * 40;
      if (Math.abs(scrolled) < WHEEL_STEP) return;
      step(scrolled < 0);
      scrolled = 0;
    };
    let pinch: { distance: number; scale: number } | null = null;
    const onStart = ({ touches }: TouchEvent) => {
      pinch = touches.length === 2 ? { distance: distance(touches), scale: current() } : null;
    };
    const onMove = (event: TouchEvent) => {
      if (!pinch?.distance || event.touches.length !== 2) return;
      event.preventDefault();
      scaleTo(pinch.scale * (distance(event.touches) / pinch.distance));
    };
    const onEnd = ({ touches }: TouchEvent) => {
      if (touches.length < 2) pinch = null;
    };
    element.addEventListener("wheel", onWheel, { passive: false });
    element.addEventListener("touchstart", onStart, { passive: true });
    element.addEventListener("touchmove", onMove, { passive: false });
    element.addEventListener("touchend", onEnd);
    element.addEventListener("touchcancel", onEnd);
    return () => {
      element.removeEventListener("wheel", onWheel);
      element.removeEventListener("touchstart", onStart);
      element.removeEventListener("touchmove", onMove);
      element.removeEventListener("touchend", onEnd);
      element.removeEventListener("touchcancel", onEnd);
    };
  }, [element]);

  return [{ scale, smaller, larger, reset }, attach];
}
