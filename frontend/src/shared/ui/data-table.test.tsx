import { act, fireEvent, renderHook, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";

import { useCursorPager } from "@/shared/lib/cursor";
import { renderWithProviders } from "../../test/render";

import { DataTable, dataColumns } from "./data-table";

type Row = { id: string; name: string };
const col = dataColumns<Row>();
const COLUMNS = col.columns([col.accessor("name", { header: () => "Nama" })]);

function renderTable(props: Partial<Parameters<typeof DataTable<Row>>[0]> = {}) {
  return renderWithProviders(
    <DataTable<Row>
      caption="Contoh"
      columns={COLUMNS}
      data={[]}
      getRowId={(row) => row.id}
      loading={false}
      error={null}
      onRetry={() => undefined}
      emptyText="Kosong."
      {...props}
    />,
  );
}

describe("DataTable (FE §16)", () => {
  it("menampilkan baris", () => {
    renderTable({ data: [{ id: "1", name: "SMA A" }] });
    expect(screen.getByRole("columnheader", { name: "Nama" })).toBeTruthy();
    expect(screen.getByRole("cell", { name: "SMA A" })).toBeTruthy();
  });

  it("status kosong, memuat, dan galat dengan coba lagi", () => {
    const { rerender } = renderTable();
    expect(screen.getByText("Kosong.")).toBeTruthy();
    rerender(<></>);
    const onRetry = vi.fn();
    renderTable({ loading: true });
    expect(screen.getByText("Memuat…")).toBeTruthy();
    renderTable({ error: "Anda tidak memiliki izin.", onRetry });
    expect(screen.getByRole("alert").textContent).toBe("Anda tidak memiliki izin.");
    fireEvent.click(screen.getByRole("button", { name: "Coba lagi" }));
    expect(onRetry).toHaveBeenCalled();
  });

  it("pager cursor: berikutnya memakai next_cursor, sebelumnya kembali", () => {
    const { result } = renderHook(() => useCursorPager());
    const view = renderTable({
      data: [{ id: "1", name: "A" }],
      pagination: { pager: result.current, nextCursor: "c2" },
    });
    expect(screen.getByRole<HTMLButtonElement>("button", { name: "Sebelumnya" }).disabled).toBe(
      true,
    );
    act(() => fireEvent.click(screen.getByRole("button", { name: "Berikutnya" })));
    expect(result.current.cursor).toBe("c2");
    view.unmount();
    renderTable({ pagination: { pager: result.current, nextCursor: null } });
    expect(screen.getByRole<HTMLButtonElement>("button", { name: "Berikutnya" }).disabled).toBe(
      true,
    );
    act(() => fireEvent.click(screen.getByRole("button", { name: "Sebelumnya" })));
    expect(result.current.cursor).toBeUndefined();
  });
});
