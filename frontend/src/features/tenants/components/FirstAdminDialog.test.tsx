import { fireEvent, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";

import { renderWithProviders } from "../../../test/render";
import type { CreatedTenant } from "../api";

import { FirstAdminDialog } from "./FirstAdminDialog";

describe("FirstAdminDialog (Q-102)", () => {
  it("password ditampilkan sekali dan dapat disalin", async () => {
    const writeText = vi.fn(async () => undefined);
    Object.defineProperty(navigator, "clipboard", { value: { writeText }, configurable: true });
    const onClose = vi.fn();
    const created = {
      tenant: { name: "SMA Contoh" },
      admin: { username: "admin", password: "sandi-sekali" },
    } as CreatedTenant;
    renderWithProviders(<FirstAdminDialog created={created} onClose={onClose} />);
    expect(screen.getByText("sandi-sekali")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Salin password" }));
    expect(await screen.findByText("Password disalin.")).toBeTruthy();
    expect(writeText).toHaveBeenCalledWith("sandi-sekali");
    fireEvent.click(screen.getByRole("button", { name: "Sudah dicatat" }));
    expect(onClose).toHaveBeenCalled();
  });
});
