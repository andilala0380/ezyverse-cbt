import { fireEvent, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { ApiError } from "@/shared/lib/api-client";

import { renderWithProviders } from "../../../test/render";
import { samplePackage } from "../pages/test-utils";
import { SharePackageDialog } from "./SharePackageDialog";

const api = vi.hoisted(() => ({
  getPackage: vi.fn(),
  listShareRecipients: vi.fn(),
  setShares: vi.fn(),
}));
vi.mock("../api", () => api);

const teacher = (id: string, name: string | null) => ({
  user_id: id,
  name,
  username: `user-${id}`,
});
const ANI = teacher("ani", "Bu Ani");
const BUDI = teacher("budi", "Pak Budi");
const CITRA = teacher("citra", null);

const open = () => {
  const onClose = vi.fn();
  renderWithProviders(<SharePackageDialog pkg={samplePackage()} onClose={onClose} />);
  return { onClose };
};
/** Daftar combobox dibuka lewat tombolnya; di jsdom mengetik saja tidak membukanya. */
const openPicker = async () => {
  const input = await screen.findByRole("combobox", { name: "Tambah guru" });
  fireEvent.click(
    within(input.parentElement as HTMLElement).getByRole("button", { name: "Tampilkan pilihan" }),
  );
  return input;
};
const save = () => fireEvent.click(screen.getByRole("button", { name: "Simpan" }));

beforeEach(() => {
  api.getPackage.mockResolvedValue(samplePackage());
  api.listShareRecipients.mockImplementation(async (_id, { cursor }: { cursor?: string }) =>
    cursor ? { items: [CITRA], next_cursor: null } : { items: [ANI, BUDI], next_cursor: "c" },
  );
  api.setShares.mockResolvedValue(samplePackage());
});
afterEach(() => vi.resetAllMocks());

describe("berbagi paket (PRD QB-15; ADR-0020)", () => {
  it("semua halaman guru dapat dipilih; penerima baru hanya dapat melihat", async () => {
    const { onClose } = open();
    expect(await screen.findByText("Belum dibagikan kepada siapa pun.")).toBeTruthy();
    await openPicker();
    expect(await screen.findByRole("option", { name: "Bu Ani (user-ani)" })).toBeTruthy();
    fireEvent.click(await screen.findByRole("option", { name: "user-citra" }));
    expect(await screen.findByRole("combobox", { name: "Akses user-citra" })).toBeTruthy();
    // Guru yang sudah dipilih tidak ditawarkan lagi.
    const picker = await openPicker();
    await screen.findByRole("option", { name: "Bu Ani (user-ani)" });
    expect(screen.queryByRole("option", { name: "user-citra" })).toBeNull();
    fireEvent.keyDown(picker, { key: "Escape" });
    await waitFor(() => expect(screen.queryByRole("option")).toBeNull());
    save();
    await waitFor(() => expect(onClose).toHaveBeenCalledTimes(1));
    expect(api.setShares).toHaveBeenCalledExactlyOnceWith("p1", [
      { user_id: "citra", mode: "view" },
    ]);
  });

  it("akses diubah dan penerima dilepas; akun tidak aktif diberitahukan lalu ikut dilepas", async () => {
    api.getPackage.mockResolvedValue(
      samplePackage({
        shares: [
          { user_id: "ani", mode: "copy" },
          { user_id: "budi", mode: "view" },
          { user_id: "keluar", mode: "view" },
        ],
      }),
    );
    open();
    expect(await screen.findByText(/^Akun tidak aktif\. Dilepas/)).toBeTruthy();
    expect(screen.getByRole("combobox", { name: /^Akses Bu Ani/ }).textContent).toContain(
      "Lihat dan salin",
    );
    fireEvent.click(screen.getByRole("button", { name: "Lepas Bu Ani (user-ani)" }));
    fireEvent.click(screen.getByRole("combobox", { name: /^Akses Pak Budi/ }));
    const copy = await screen.findByRole("option", { name: "Lihat dan salin" });
    // `Select` hanya menerima klik pada opsi yang sedang disorot.
    fireEvent.mouseMove(copy);
    await waitFor(() => expect(copy.hasAttribute("data-highlighted")).toBe(true));
    fireEvent.click(copy);
    save();
    await waitFor(() =>
      expect(api.setShares).toHaveBeenCalledExactlyOnceWith("p1", [
        { user_id: "budi", mode: "copy" },
      ]),
    );
  });

  it("penerima dinonaktifkan selama dialog terbuka: daftar diperbarui, pilihan lain tetap", async () => {
    api.getPackage.mockResolvedValue(
      samplePackage({
        shares: [
          { user_id: "ani", mode: "view" },
          { user_id: "budi", mode: "view" },
        ],
      }),
    );
    api.setShares.mockRejectedValueOnce(
      new ApiError(422, {
        code: "validation_failed",
        message: "Ditolak server.",
        details: { fields: [{ field: "shares[0].user_id", code: "invalid" }] },
      }),
    );
    const { onClose } = open();
    await screen.findByRole("combobox", { name: /^Akses Bu Ani/ });
    api.listShareRecipients.mockResolvedValue({ items: [BUDI], next_cursor: null });
    save();
    expect((await screen.findByRole("alert")).textContent).toContain("baru saja dinonaktifkan");
    expect(await screen.findByText(/^Akun tidak aktif/)).toBeTruthy();
    expect(onClose).not.toHaveBeenCalled();
    save();
    await waitFor(() => expect(onClose).toHaveBeenCalledTimes(1));
    expect(api.setShares).toHaveBeenLastCalledWith("p1", [{ user_id: "budi", mode: "view" }]);
  });

  it("daftar yang gagal dimuat tidak dapat disimpan", async () => {
    api.listShareRecipients.mockRejectedValue(
      new ApiError(403, { code: "forbidden", message: "Anda tidak berhak.", details: {} }),
    );
    open();
    expect(await screen.findByRole("alert")).toBeTruthy();
    expect(screen.getByRole("button", { name: "Simpan" })).toHaveProperty("disabled", true);
  });
});
