import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { I18nextProvider } from "react-i18next";
import { describe, expect, it, vi } from "vitest";

import { i18n } from "@/shared/i18n";

import { ActAsSwitcher, needsActAs, type ActAsRole } from "./act-as-switcher";

const ROLES: ActAsRole[] = [
  { id: "a", name: "Peran A", active: true },
  { id: "b", name: "Peran B", active: false },
];

function renderSwitcher(props: Partial<Parameters<typeof ActAsSwitcher>[0]> = {}) {
  const onApply = vi.fn(() => Promise.resolve(true));
  render(
    <I18nextProvider i18n={i18n}>
      <ActAsSwitcher
        roles={ROLES}
        switchRequired={false}
        pending={false}
        error={null}
        onApply={onApply}
        {...props}
      />
    </I18nextProvider>,
  );
  return onApply;
}

const trigger = () =>
  screen.getByRole("button", { name: i18n.t("auth.act_as.trigger", { roles: "Peran A" }) });

describe("ActAsSwitcher (FE §9)", () => {
  it("tampil hanya bila ada lebih dari satu kombinasi peran", () => {
    expect(needsActAs(ROLES, false)).toBe(true);
    expect(needsActAs([{ id: "a", name: "A", active: true }], true)).toBe(false);
    expect(
      needsActAs(
        ROLES.map((r) => ({ ...r, active: true })),
        false,
      ),
    ).toBe(false);
    expect(
      needsActAs(
        ROLES.map((r) => ({ ...r, active: true })),
        true,
      ),
    ).toBe(true);
  });

  it("tidak dirender bila semua peran aktif", () => {
    renderSwitcher({ roles: ROLES.map((r) => ({ ...r, active: true })) });
    expect(screen.queryByRole("button")).toBeNull();
  });

  it("mengirim peran terpilih lalu menutup", async () => {
    const onApply = renderSwitcher();
    fireEvent.click(trigger());
    fireEvent.click(await screen.findByRole("checkbox", { name: "Peran A" }));
    fireEvent.click(screen.getByRole("checkbox", { name: "Peran B" }));
    fireEvent.click(screen.getByRole("button", { name: i18n.t("auth.act_as.apply") }));
    expect(onApply).toHaveBeenCalledWith(["b"]);
    await waitFor(() => expect(screen.queryByRole("checkbox")).toBeNull());
  });

  it("menampilkan galat server dan tetap terbuka bila gagal", async () => {
    const onApply = vi.fn(() => Promise.resolve(false));
    renderSwitcher({ onApply, error: "Peran bentrok (DSD)." });
    fireEvent.click(trigger());
    expect((await screen.findByRole("alert")).textContent).toBe("Peran bentrok (DSD).");
    fireEvent.click(screen.getByRole("button", { name: i18n.t("auth.act_as.apply") }));
    await waitFor(() => expect(onApply).toHaveBeenCalledWith(["a"]));
    expect(screen.getByRole("checkbox", { name: "Peran A" })).toBeDefined();
  });
});
