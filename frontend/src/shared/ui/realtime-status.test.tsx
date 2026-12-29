import { screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";

import { renderWithProviders } from "../../test/render";

import { RealtimeStatus } from "./realtime-status";

describe("RealtimeStatus (FE §10.4)", () => {
  it("hanya tampil saat realtime terputus", () => {
    const { unmount } = renderWithProviders(<RealtimeStatus disconnected={false} />);
    expect(screen.getByRole("status").textContent).toBe("");
    unmount();
    renderWithProviders(<RealtimeStatus disconnected />);
    expect(screen.getByRole("status").textContent).toBe("Realtime terputus");
  });
});
