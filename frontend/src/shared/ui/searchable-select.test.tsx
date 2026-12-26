import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { useState } from "react";
import { I18nextProvider } from "react-i18next";
import { describe, expect, it, vi } from "vitest";

import { i18n } from "@/shared/i18n";

import { SearchableSelect } from "./searchable-select";

const OPTIONS = [
  { value: "r1", label: "Lab A" },
  { value: "r2", label: "Lab B" },
];

function Harness({
  initial = null,
  allowCustom = true,
  onSubmit,
}: {
  initial?: string | null;
  allowCustom?: boolean;
  onSubmit?: () => void;
}) {
  const [value, setValue] = useState<string | null>(initial);
  return (
    <I18nextProvider i18n={i18n}>
      <form
        onSubmit={(event) => {
          event.preventDefault();
          onSubmit?.();
        }}
      >
        <SearchableSelect
          label="Ruang"
          options={[...OPTIONS]}
          value={value}
          onChange={setValue}
          emptyText="Tidak ada"
          allowCustom={allowCustom}
          clearable
        />
        <output>{value ?? "kosong"}</output>
      </form>
    </I18nextProvider>
  );
}

const input = () => screen.getByRole("combobox", { name: "Ruang" });
/** Di jsdom daftar dibuka lewat tombolnya. */
const type = (text: string) => {
  fireEvent.click(screen.getByRole("button", { name: "Tampilkan pilihan" }));
  fireEvent.change(input(), { target: { value: text } });
};

describe("SearchableSelect (FE §16, MST-05)", () => {
  it('teks di luar daftar dipilih lewat Gunakan "…"', async () => {
    render(<Harness />);
    type("Aula Baru");
    fireEvent.click(await screen.findByRole("option", { name: 'Gunakan "Aula Baru"' }));
    await waitFor(() => expect(screen.getByRole("status").textContent).toBe("Aula Baru"));
    expect(input()).toHaveProperty("value", "Aula Baru");
  });

  it("teks yang sedang diketik tidak hilang saat induk dirender ulang", async () => {
    const view = render(<Harness />);
    type("Aula");
    await screen.findByRole("option", { name: /Gunakan/ });
    view.rerender(<Harness />);
    expect(input()).toHaveProperty("value", "Aula");
  });

  it("nama yang sudah ada tidak ditawarkan sebagai nilai baru", async () => {
    render(<Harness />);
    type("lab a");
    fireEvent.click(await screen.findByRole("option", { name: "Lab A" }));
    expect(screen.queryByRole("option", { name: /Gunakan/ })).toBeNull();
    await waitFor(() => expect(screen.getByRole("status").textContent).toBe("r1"));
  });

  it("tanpa allowCustom tidak ada pilihan baru", async () => {
    render(<Harness allowCustom={false} />);
    type("Aula");
    expect(await screen.findByText("Tidak ada")).toBeTruthy();
    expect(screen.queryByRole("option")).toBeNull();
  });

  it("nilai di luar daftar tetap tampil dan dapat dikosongkan", async () => {
    render(<Harness initial="Gudang" />);
    expect(input()).toHaveProperty("value", "Gudang");
    fireEvent.click(screen.getByRole("button", { name: "Kosongkan pilihan" }));
    await waitFor(() => expect(screen.getByRole("status").textContent).toBe("kosong"));
  });

  it("Enter memilih opsi yang disorot dan tidak mengirim form", async () => {
    const onSubmit = vi.fn();
    render(<Harness onSubmit={onSubmit} />);
    type("Lab B");
    await screen.findByRole("option", { name: "Lab B" });
    fireEvent.keyDown(input(), { key: "ArrowDown" });
    await waitFor(() =>
      expect(screen.getByRole("option", { name: "Lab B" }).hasAttribute("data-highlighted")).toBe(
        true,
      ),
    );
    expect(fireEvent.keyDown(input(), { key: "Enter" })).toBe(false);
    await waitFor(() => expect(screen.getByRole("status").textContent).toBe("r2"));
    expect(fireEvent.keyDown(input(), { key: "Enter" })).toBe(false);
    expect(onSubmit).not.toHaveBeenCalled();
  });
});
