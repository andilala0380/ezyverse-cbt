import { fireEvent, screen, waitFor, within } from "@testing-library/react";
import { act } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { useSession } from "@/shared/lib/session";
import { TooltipProvider } from "@/shared/ui/tooltip-provider";
import "@/shared/i18n/staff";

import { renderWithProviders } from "../../../test/render";

import SettingsPage from "./SettingsPage";

const api = vi.hoisted(() => ({
  getSettings: vi.fn(),
  updateSettings: vi.fn(),
  getAutoSubmitPreview: vi.fn(),
}));
vi.mock("../api", () => api);

const NAME = "Kumpulkan otomatis saat waktu habis";
const EXPIRED = {
  total: 13,
  exams: [
    { exam_id: "e1", title: "PAS Matematika", count: 12 },
    { exam_id: "e2", title: "PAS Susulan", count: 1 },
  ],
};

async function open(enabled: boolean, permissions = ["settings:view", "settings:security"]) {
  api.getSettings.mockResolvedValue({ auto_submit_expired: enabled });
  act(() => useSession.getState().setPermissions(permissions));
  renderWithProviders(
    <TooltipProvider>
      <SettingsPage />
    </TooltipProvider>,
  );
  return screen.findByRole("switch", { name: NAME });
}

const checked = () => screen.getByRole("switch", { name: NAME }).getAttribute("aria-checked");
const confirm = () => screen.getByRole<HTMLButtonElement>("button", { name: "Nyalakan" });

beforeEach(() => {
  api.updateSettings.mockImplementation((body: unknown) => Promise.resolve(body));
  api.getAutoSubmitPreview.mockResolvedValue(EXPIRED);
});

afterEach(() => {
  act(() => useSession.getState().clear());
  vi.resetAllMocks();
});

describe("SettingsPage (PRC-11, SET-02)", () => {
  it("menyalakan menyebut jumlah siswa per ujian dan baru disimpan setelah dikonfirmasi", async () => {
    fireEvent.click(await open(false));
    const dialog = await screen.findByRole("alertdialog");
    expect(confirm().disabled).toBe(true);
    await within(dialog).findByText(
      "13 siswa sudah melewati waktunya dan akan langsung dikumpulkan:",
    );
    const rows = within(dialog).getAllByRole("listitem");
    expect(rows.map((row) => row.textContent)).toEqual([
      "PAS Matematika: 12 siswa",
      "PAS Susulan: 1 siswa",
    ]);
    expect(api.updateSettings).not.toHaveBeenCalled();

    fireEvent.click(confirm());
    await waitFor(() => expect(screen.queryByRole("alertdialog")).toBe(null));
    expect(api.updateSettings.mock.calls[0]?.[0]).toEqual({ auto_submit_expired: true });
    expect(checked()).toBe("true");
  });

  it("tanpa siswa yang lewat waktu tetap meminta konfirmasi; batal tidak menyimpan", async () => {
    api.getAutoSubmitPreview.mockResolvedValue({ total: 0, exams: [] });
    fireEvent.click(await open(false));
    await screen.findByText(/^Saat ini tidak ada siswa yang waktunya sudah habis/);
    fireEvent.click(screen.getByRole("button", { name: "Batal" }));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).toBe(null));
    expect(api.updateSettings).not.toHaveBeenCalled();
    expect(checked()).toBe("false");
  });

  it("jumlahnya dihitung ulang setiap kali dialog dibuka", async () => {
    const toggle = await open(false);
    fireEvent.click(toggle);
    await screen.findByText(/^13 siswa/);
    fireEvent.click(screen.getByRole("button", { name: "Batal" }));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).toBe(null));
    api.getAutoSubmitPreview.mockResolvedValue({ ...EXPIRED, total: 14 });
    fireEvent.click(toggle);
    await screen.findByText(/^14 siswa/);
  });

  it("jumlah yang gagal dihitung menahan konfirmasi sampai berhasil", async () => {
    api.getAutoSubmitPreview.mockRejectedValueOnce(new Error("putus"));
    fireEvent.click(await open(false));
    const retry = await screen.findByRole("button", { name: "Coba lagi" });
    expect(confirm().disabled).toBe(true);
    fireEvent.click(retry);
    await screen.findByText(/^13 siswa/);
    expect(confirm().disabled).toBe(false);
  });

  it("gagal menyimpan: dialog tetap terbuka dengan alasannya", async () => {
    api.updateSettings.mockRejectedValue(new Error("putus"));
    fireEvent.click(await open(false));
    await screen.findByText(/^13 siswa/);
    fireEvent.click(confirm());
    const dialog = screen.getByRole("alertdialog");
    await within(dialog).findByRole("alert");
    fireEvent.click(screen.getByRole("button", { name: "Batal" }));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).toBe(null));
    expect(checked()).toBe("false");
  });

  it("mematikan langsung disimpan tanpa konfirmasi", async () => {
    fireEvent.click(await open(true));
    await waitFor(() => expect(checked()).toBe("false"));
    expect(api.updateSettings.mock.calls[0]?.[0]).toEqual({ auto_submit_expired: false });
    expect(api.getAutoSubmitPreview).not.toHaveBeenCalled();
    expect(screen.queryByRole("alertdialog")).toBe(null);
  });

  it("tanpa settings:security sakelar hanya dapat dilihat", async () => {
    const toggle = await open(true, ["settings:view"]);
    expect(toggle.getAttribute("aria-disabled") ?? toggle.getAttribute("disabled")).not.toBe(null);
    screen.getByText("Anda dapat melihat pengaturan ini, tetapi tidak dapat mengubahnya.");
    fireEvent.click(toggle);
    expect(api.updateSettings).not.toHaveBeenCalled();
  });
});
