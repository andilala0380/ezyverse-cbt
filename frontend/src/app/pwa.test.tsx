import "fake-indexeddb/auto";

import { act, screen, waitFor } from "@testing-library/react";
import { useNavigate } from "react-router";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import * as offline from "@/shared/lib/offline";
import { useSession } from "@/shared/lib/session";

import { renderWithProviders } from "../test/render";
import { signIn } from "../test/session";

import { PwaUpdatePrompt } from "./pwa";

const { updateServiceWorker } = vi.hoisted(() => ({ updateServiceWorker: vi.fn() }));
vi.mock("virtual:pwa-register/react", () => ({
  useRegisterSW: () => ({ needRefresh: [true], updateServiceWorker }),
}));

function open(route: string) {
  function Links() {
    const navigate = useNavigate();
    return <button onClick={() => void navigate("/exam")}>{"daftar"}</button>;
  }
  return renderWithProviders(
    <>
      <PwaUpdatePrompt />
      <Links />
    </>,
    { route },
  );
}

/** Pemeriksaan ujian di perangkat sudah selesai. */
async function checked(spy: { mock: { results: { value: unknown }[] } }) {
  await waitFor(() => expect(spy.mock.results.length).toBeGreaterThan(0));
  await act(async () => void (await spy.mock.results.at(-1)?.value));
}

beforeEach(() => signIn("siswa-a"));
afterEach(async () => {
  await (await offline.openLocalExam("p1", "e1"))?.clear();
  act(() => useSession.getState().clear());
  vi.restoreAllMocks();
  updateServiceWorker.mockClear();
});

describe("pembaruan aplikasi (FE §12; F1-13.3)", () => {
  it("ditunda selama ada ujian di perangkat ini, lalu diterapkan setelah ujian selesai", async () => {
    const local = await offline.openLocalExam("p1", "e1");
    const spy = vi.spyOn(offline, "hasLocalExam");
    const first = open("/exam");
    await checked(spy);
    expect(updateServiceWorker).not.toHaveBeenCalled();
    first.unmount();

    await local?.clear();
    open("/exam");
    await waitFor(() => expect(updateServiceWorker).toHaveBeenCalledWith(true));
  });

  it("tidak diterapkan di halaman pengerjaan; baru setelah kembali ke daftar", async () => {
    const spy = vi.spyOn(offline, "hasLocalExam");
    open("/exam/e1/kerjakan");
    await act(async () => undefined);
    expect(spy).not.toHaveBeenCalled();
    expect(updateServiceWorker).not.toHaveBeenCalled();
    act(() => screen.getByRole("button", { name: "daftar" }).click());
    await waitFor(() => expect(updateServiceWorker).toHaveBeenCalledTimes(1));
  });
});
