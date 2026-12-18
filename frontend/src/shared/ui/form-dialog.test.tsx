import { fireEvent, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";

import { renderWithProviders } from "../../test/render";

import { FormDialog } from "./form-dialog";

function renderDialog(dirty: boolean) {
  const onClose = vi.fn();
  const onSubmit = vi.fn((event: { preventDefault: () => void }) => event.preventDefault());
  renderWithProviders(
    <FormDialog
      open
      title="Ubah"
      submitLabel="Simpan"
      dirty={dirty}
      pending={false}
      error="Pesan server."
      onSubmit={onSubmit}
      onClose={onClose}
    >
      <input aria-label="Nama" />
    </FormDialog>,
  );
  return { onClose, onSubmit };
}

describe("FormDialog (FE §17)", () => {
  it("menampilkan galat server dan mengirim form", () => {
    const { onSubmit } = renderDialog(false);
    expect(screen.getByRole("alert").textContent).toBe("Pesan server.");
    fireEvent.click(screen.getByRole("button", { name: "Simpan" }));
    expect(onSubmit).toHaveBeenCalled();
  });

  it("tanpa perubahan: Batal langsung menutup", () => {
    const { onClose } = renderDialog(false);
    fireEvent.click(screen.getByRole("button", { name: "Batal" }));
    expect(onClose).toHaveBeenCalled();
  });

  it("ada perubahan: Batal meminta konfirmasi membuang perubahan", async () => {
    const { onClose } = renderDialog(true);
    fireEvent.click(screen.getByRole("button", { name: "Batal" }));
    expect(onClose).not.toHaveBeenCalled();
    fireEvent.click(await screen.findByRole("button", { name: "Buang" }));
    expect(onClose).toHaveBeenCalled();
  });
});
