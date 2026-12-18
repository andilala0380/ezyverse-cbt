import { fireEvent, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";

import { ApiError } from "@/shared/lib/api-client";

import { renderWithProviders } from "../../../test/render";
import type { Tenant } from "../api";

import { ImpersonateDialog } from "./ImpersonateDialog";

const { impersonate, openImpersonationTab } = vi.hoisted(() => ({
  impersonate: vi.fn(),
  openImpersonationTab: vi.fn(),
}));
vi.mock("../api", () => ({ impersonate }));
vi.mock("@/shared/lib/impersonation", () => ({ openImpersonationTab }));

const TENANT = {
  id: "t1",
  name: "SMA Contoh",
  default_host: "sma-contoh.goschool.id",
} as Tenant;

afterEach(() => vi.clearAllMocks());

function setup() {
  const onClose = vi.fn();
  renderWithProviders(<ImpersonateDialog tenant={TENANT} onClose={onClose} />);
  const submit = () => fireEvent.click(screen.getByRole("button", { name: "Mulai impersonasi" }));
  const reason = (value: string) =>
    fireEvent.change(screen.getByLabelText("Alasan"), { target: { value } });
  return { onClose, submit, reason };
}

describe("ImpersonateDialog (PLT-04, Q-107 a)", () => {
  it("alasan wajib: tab tidak dibuka dan API tidak dipanggil", () => {
    const { submit, reason } = setup();
    reason("   ");
    submit();
    expect(screen.getByLabelText("Alasan").getAttribute("aria-invalid")).toBe("true");
    expect(openImpersonationTab).not.toHaveBeenCalled();
    expect(impersonate).not.toHaveBeenCalled();
  });

  it("tab dibuka sebelum API dipanggil, lalu token diserahkan ke tab itu", async () => {
    const order: string[] = [];
    const handoff = { deliver: vi.fn(), cancel: vi.fn() };
    openImpersonationTab.mockImplementation(() => (order.push("open"), handoff));
    impersonate.mockImplementation(async () => {
      order.push("api");
      return { access_token: "tok", ends_at: "2026-12-18T10:00:00Z", expires_in: 3600 };
    });
    const { onClose, submit, reason } = setup();
    reason(" Tiket #12 ");
    submit();
    await waitFor(() => expect(onClose).toHaveBeenCalled());
    expect(order).toEqual(["open", "api"]);
    expect(openImpersonationTab).toHaveBeenCalledWith("sma-contoh.goschool.id");
    expect(impersonate).toHaveBeenCalledWith("t1", "Tiket #12");
    expect(handoff.deliver).toHaveBeenCalledWith({
      access_token: "tok",
      ends_at: "2026-12-18T10:00:00Z",
    });
    expect(handoff.cancel).not.toHaveBeenCalled();
  });

  it("galat API menutup tab dan menampilkan pesan server", async () => {
    const handoff = { deliver: vi.fn(), cancel: vi.fn() };
    openImpersonationTab.mockReturnValue(handoff);
    impersonate.mockRejectedValue(
      new ApiError(403, { code: "forbidden", message: "Anda tidak memiliki izin.", details: {} }),
    );
    const { onClose, submit, reason } = setup();
    reason("Tiket #12");
    submit();
    expect((await screen.findByRole("alert")).textContent).toBe("Anda tidak memiliki izin.");
    expect(handoff.cancel).toHaveBeenCalled();
    expect(handoff.deliver).not.toHaveBeenCalled();
    expect(onClose).not.toHaveBeenCalled();
  });

  it("popup diblokir: tidak memanggil API", () => {
    openImpersonationTab.mockReturnValue(null);
    const { submit, reason } = setup();
    reason("Tiket #12");
    submit();
    expect(screen.getByRole("alert").textContent).toMatch(/memblokir tab baru/);
    expect(impersonate).not.toHaveBeenCalled();
  });
});
