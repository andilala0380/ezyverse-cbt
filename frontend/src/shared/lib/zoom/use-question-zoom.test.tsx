import { act, createEvent, fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";

import { useQuestionZoom } from "./use-question-zoom";

function Page({ user = "s1" }: { user?: string }) {
  const [zoom, attach] = useQuestionZoom(user);
  return (
    <>
      <output>{zoom.scale}</output>
      <button type="button" onClick={zoom.larger} />
      <div ref={attach} data-testid="card" />
    </>
  );
}
const scale = () => Number(screen.getByRole("status").textContent);
const card = () => screen.getByTestId("card");
/** `true` bila zoom bawaan browser ditahan. */
const key = (name: string, over: object = { ctrlKey: true }) =>
  !fireEvent.keyDown(document.body, { key: name, ...over });
const wheel = (target: Element, deltaY: number, over: object = { ctrlKey: true }) => {
  const event = createEvent.wheel(target, { deltaY, ...over });
  return !fireEvent(target, event);
};
const touches = (gap: number) => ({
  touches: [
    { clientX: 0, clientY: 0 },
    { clientX: gap, clientY: 0 },
  ],
});

describe("useQuestionZoom (STU-08; FE §11.6; Q-153 a)", () => {
  it("Ctrl + plus, minus, dan 0 berlaku di seluruh halaman, 10% per tekan", () => {
    render(<Page />);
    expect(key("+")).toBe(true);
    expect(key("=", { metaKey: true })).toBe(true);
    expect(scale()).toBe(120);
    expect(key("-")).toBe(true);
    expect(scale()).toBe(110);
    expect(key("0")).toBe(true);
    expect(scale()).toBe(100);
  });

  it("tanpa Ctrl, dengan Alt, atau tombol lain tidak ditahan", () => {
    render(<Page />);
    expect(key("+", {})).toBe(false);
    expect(key("+", { ctrlKey: true, altKey: true })).toBe(false);
    expect(key("a")).toBe(false);
    expect(scale()).toBe(100);
  });

  it("dibatasi 50–300%", () => {
    render(<Page />);
    for (let i = 0; i < 30; i++) key("+");
    expect(scale()).toBe(300);
    for (let i = 0; i < 40; i++) key("-");
    expect(scale()).toBe(50);
  });

  it("Ctrl + scroll: satu takik satu langkah, dan hanya ditahan di atas soal", () => {
    render(<Page />);
    expect(wheel(card(), -100)).toBe(true);
    expect(scale()).toBe(110);
    expect(wheel(card(), 3, { ctrlKey: true, deltaMode: 1 })).toBe(true);
    expect(scale()).toBe(100);
    expect(wheel(card(), -100, {})).toBe(false);
    expect(wheel(document.body, -100)).toBe(false);
    expect(scale()).toBe(100);
  });

  it("cubitan touchpad: event kecil dijumlahkan, bukan satu langkah per event", () => {
    render(<Page />);
    for (let i = 0; i < 10; i++) wheel(card(), -5);
    expect(scale()).toBe(110);
  });

  it("cubit dua jari mengikuti jarak jari; satu jari tetap menggulir", () => {
    render(<Page />);
    fireEvent.touchStart(card(), touches(100));
    expect(fireEvent.touchMove(card(), touches(150))).toBe(false);
    expect(scale()).toBe(150);
    fireEvent.touchMove(card(), touches(75));
    expect(scale()).toBe(75);
    fireEvent.touchEnd(card(), { touches: [{ clientX: 0, clientY: 0 }] });
    expect(fireEvent.touchMove(card(), { touches: [{ clientX: 9, clientY: 0 }] })).toBe(true);
    expect(scale()).toBe(75);
  });

  it("disimpan per siswa", () => {
    const first = render(<Page user="s1" />);
    act(() => screen.getByRole("button").click());
    first.unmount();
    const second = render(<Page user="s2" />);
    expect(scale()).toBe(100);
    second.unmount();
    render(<Page user="s1" />);
    expect(scale()).toBe(110);
  });

  it.each([
    ["cbt_exam_text_scale", "150", 150],
    ["cbt_exam_text_scale", "999", 100],
    ["cbt_exam_text_size", "sm", 90],
    ["cbt_exam_text_size", "lg", 120],
  ])("nilai v1.6 %s=%s menjadi %i%%", (name, value, expected) => {
    localStorage.setItem(name, value);
    render(<Page />);
    expect(scale()).toBe(expected);
  });
});
