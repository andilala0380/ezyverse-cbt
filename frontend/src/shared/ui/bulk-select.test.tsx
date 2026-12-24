import { act, fireEvent, screen } from "@testing-library/react";
import { useState } from "react";
import { describe, expect, it } from "vitest";

import { renderWithProviders } from "../../test/render";

import { BulkSelectControls, useSelection } from "./bulk-select";

function Harness() {
  const selection = useSelection();
  const [visibleIds, setVisibleIds] = useState(["a", "b", "c"]);
  return (
    <>
      <button type="button" onClick={() => setVisibleIds(["a"])}>
        saring-a
      </button>
      <BulkSelectControls selection={selection} visibleIds={visibleIds} />
      <output data-testid="selected">{[...selection.selected].sort().join(",")}</output>
      <button type="button" onClick={() => selection.toggle("b", true)}>
        pilih-b
      </button>
    </>
  );
}

const selectAll = () => screen.getByRole("checkbox", { name: /Pilih semua hasil/ });
const selected = () => screen.getByTestId("selected").textContent;

describe("Pilih Banyak (FE §17, PRD 9)", () => {
  it("Pilih semua tiga keadaan; pilihan yang tersaring keluar tetap terpilih", () => {
    renderWithProviders(<Harness />);
    fireEvent.click(screen.getByRole("button", { name: "Pilih Banyak" }));
    expect(selectAll().getAttribute("aria-checked")).toBe("false");

    act(() => fireEvent.click(screen.getByRole("button", { name: "pilih-b" })));
    expect(selectAll().getAttribute("aria-checked")).toBe("mixed");
    expect(screen.getByText("1 terpilih")).toBeTruthy();

    fireEvent.click(selectAll());
    expect(selected()).toBe("a,b,c");
    expect(selectAll().getAttribute("aria-checked")).toBe("true");

    // Pencarian menyembunyikan "b" dan "c": membatalkan Pilih semua hanya memengaruhi yang tampil.
    fireEvent.click(screen.getByRole("button", { name: "saring-a" }));
    fireEvent.click(selectAll());
    expect(selected()).toBe("b,c");

    fireEvent.click(screen.getByRole("button", { name: "Batal" }));
    expect(selected()).toBe("");
    expect(screen.getByRole("button", { name: "Pilih Banyak" })).toBeTruthy();
  });
});
