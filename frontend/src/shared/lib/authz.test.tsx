import { cleanup, render, renderHook, screen } from "@testing-library/react";
import { act } from "react";
import { afterEach, describe, expect, it } from "vitest";

import { CanRender, useCan } from "./authz";
import { useSession } from "./session";

afterEach(() => {
  cleanup();
  act(() => useSession.getState().clear());
});

describe("authz", () => {
  it("tanpa izin dimuat, semua aksi tersembunyi", () => {
    const { result } = renderHook(() => useCan("exams:monitor"));
    expect(result.current).toBe(false);
  });

  it("useCan mengikuti kunci izin di sesi", () => {
    const { result } = renderHook(() => useCan("exams:monitor"));
    act(() => useSession.getState().setPermissions(["exams:monitor"]));
    expect(result.current).toBe(true);
    act(() => useSession.getState().setPermissions([]));
    expect(result.current).toBe(false);
  });

  it("daftar izin: cukup salah satu (tab Tinjauan untuk access:manage atau access:review)", () => {
    const { result } = renderHook(() => useCan(["access:manage", "access:review"]));
    expect(result.current).toBe(false);
    act(() => useSession.getState().setPermissions(["access:review"]));
    expect(result.current).toBe(true);
  });

  it("CanRender menampilkan isi atau fallback", () => {
    act(() => useSession.getState().setPermissions(["students:view"]));
    render(
      <>
        <CanRender perm="students:view">
          <span>boleh</span>
        </CanRender>
        <CanRender perm="students:edit" fallback={<span>tidak</span>}>
          <span>ubah</span>
        </CanRender>
      </>,
    );
    expect(screen.getByText("boleh")).toBeDefined();
    expect(screen.getByText("tidak")).toBeDefined();
    expect(screen.queryByText("ubah")).toBeNull();
  });
});
