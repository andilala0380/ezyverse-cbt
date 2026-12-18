import { screen } from "@testing-library/react";
import { act } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";

import { ME_KEY } from "@/shared/lib/me";
import { useSession } from "@/shared/lib/session";

import { renderWithProviders } from "../../test/render";

import { ImpersonationBanner } from "./ImpersonationBanner";

afterEach(() => {
  vi.useRealTimers();
  act(() => useSession.getState().clear());
});

function renderWithMe(endsAt: string | null) {
  const view = renderWithProviders(<ImpersonationBanner />);
  act(() => {
    view.client.setQueryData(ME_KEY, { impersonation: endsAt ? { ends_at: endsAt } : null });
  });
  return view;
}

describe("ImpersonationBanner (PLT-04, Q-105)", () => {
  it("tanpa impersonasi tidak tampil", () => {
    renderWithMe(null);
    expect(screen.queryByRole("status")).toBe(null);
  });

  it("menampilkan sisa menit lalu mengakhiri sesi saat ends_at tercapai", async () => {
    vi.useFakeTimers({ toFake: ["Date", "setInterval", "clearInterval"] });
    vi.setSystemTime(new Date("2026-12-18T09:00:00Z"));
    act(() => useSession.getState().startImpersonation("tok-imp"));
    renderWithMe("2026-12-18T09:02:30Z");
    expect((await screen.findByRole("status")).textContent).toMatch(/\(3 menit lagi\)/);
    expect(useSession.getState().ended).toBe(null);

    act(() => vi.advanceTimersByTime(150_000));
    expect(useSession.getState().ended).toBe("impersonation_ended");
  });
});
