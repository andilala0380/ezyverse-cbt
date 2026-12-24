import { screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";

import { renderWithProviders } from "../../test/render";

import { SettingCard } from "./setting-card";
import { Switch } from "./switch";

/** Teks yang dirujuk `aria-describedby` sebuah elemen, digabung dengan spasi. */
function description(element: HTMLElement) {
  return (element.getAttribute("aria-describedby") ?? "")
    .split(" ")
    .map((id) => document.getElementById(id)?.textContent ?? "")
    .join(" ");
}

describe("SettingCard (FE §16, PRD EXM-02)", () => {
  it("kontrol diberi nama dari judul dan keterangan dari tooltip lewat aria-describedby", () => {
    renderWithProviders(
      <SettingCard icon={null} title="Acak Soal" description="Urutan soal diacak per peserta.">
        {(a11y) => <Switch {...a11y} checked={false} />}
      </SettingCard>,
    );
    const control = screen.getByRole("switch", { name: "Acak Soal" });
    expect(description(control)).toBe("Urutan soal diacak per peserta.");
    expect(screen.getByRole("button", { name: "Keterangan Acak Soal" })).toBeTruthy();
  });

  it("galat ikut dibacakan bersama keterangan", () => {
    renderWithProviders(
      <SettingCard icon={null} title="KKM" description="Nilai minimal." error="Isian tidak valid.">
        {(a11y) => <input {...a11y} />}
      </SettingCard>,
    );
    const control = screen.getByRole("textbox", { name: "KKM" });
    expect(description(control)).toBe("Nilai minimal. Isian tidak valid.");
    expect(screen.getByRole("alert").textContent).toBe("Isian tidak valid.");
  });
});
