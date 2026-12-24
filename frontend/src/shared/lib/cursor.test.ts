import { act, renderHook } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";

import { collectAll, pageLocally, useCursorPager } from "./cursor";

describe("pagination cursor (PRD 9, MST-10)", () => {
  it("mode Semua mengambil halaman sampai next_cursor kosong", async () => {
    const fetchPage = vi.fn(async (cursor: string | undefined) =>
      cursor === undefined
        ? { items: [1, 2], next_cursor: "c2" }
        : cursor === "c2"
          ? { items: [3], next_cursor: "c3" }
          : { items: [4], next_cursor: null },
    );
    expect(await collectAll(fetchPage)).toEqual([1, 2, 3, 4]);
    expect(fetchPage.mock.calls.map(([cursor]) => cursor)).toEqual([undefined, "c2", "c3"]);
    expect(await collectAll(fetchPage, "c3")).toEqual([4]);
  });

  it("pager menyimpan tumpukan cursor; ganti jumlah baris kembali ke halaman pertama", () => {
    const { result } = renderHook(() => useCursorPager());
    expect(result.current.pageSize).toBe(50);
    act(() => result.current.next("c2"));
    act(() => result.current.next("c3"));
    expect(result.current.cursor).toBe("c3");
    act(() => result.current.prev());
    expect(result.current).toMatchObject({ cursor: "c2", canPrev: true });
    act(() => result.current.setPageSize("all"));
    expect(result.current).toMatchObject({ pageSize: "all", cursor: undefined, canPrev: false });
  });

  it("pageLocally memotong daftar utuh di browser dengan cursor berupa offset (Q-138)", () => {
    const items = Array.from({ length: 23 }, (_, index) => index);
    expect(pageLocally(items, { pageSize: 10, cursor: undefined })).toEqual({
      rows: items.slice(0, 10),
      nextCursor: "10",
    });
    expect(pageLocally(items, { pageSize: 10, cursor: "20" })).toEqual({
      rows: [20, 21, 22],
      nextCursor: null,
    });
    expect(pageLocally(items, { pageSize: "all", cursor: "10" })).toEqual({
      rows: items,
      nextCursor: null,
    });
    expect(pageLocally([], { pageSize: 25, cursor: undefined })).toEqual({
      rows: [],
      nextCursor: null,
    });
  });
});
