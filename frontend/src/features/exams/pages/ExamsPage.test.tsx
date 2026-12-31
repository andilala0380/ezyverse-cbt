import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";

import { useSession } from "@/shared/lib/session";

import ExamsPage from "./ExamsPage";
import { renderRoutes, sampleExam } from "./test-utils";

const api = vi.hoisted(() => ({
  listExams: vi.fn(),
  deleteExam: vi.fn(),
  listSubjects: vi.fn(),
  listExamTypes: vi.fn(),
}));
vi.mock("../api", () => api);

function setup(...permissions: string[]) {
  act(() => useSession.getState().setPermissions(permissions));
  api.listExams.mockResolvedValue({ items: [sampleExam()], next_cursor: null });
  api.listSubjects.mockResolvedValue([{ id: "s1", code: "MTK", name: "Matematika" }]);
  api.listExamTypes.mockResolvedValue([{ id: "t1", code: "PTS", name: "Penilaian Tengah" }]);
  return renderRoutes(
    [
      { path: "/admin/exams", element: <ExamsPage /> },
      { path: "/admin/exams/new", element: "form-baru" },
      { path: "/admin/exams/:id", element: "form-ubah" },
      { path: "/admin/exams/:id/violations", element: "laporan" },
    ],
    "/admin/exams",
  );
}

afterEach(() => {
  act(() => useSession.getState().clear());
  vi.clearAllMocks();
});

describe("ExamsPage (PRD EXM-01, Q-139)", () => {
  it("menampilkan ujian dengan nama mapel, jenis ujian, durasi, soal, dan token", async () => {
    setup("exams:view");
    const row = (await screen.findByRole("link", { name: "PTS Matematika" })).closest("tr");
    const cells = within(row as HTMLElement);
    expect(await cells.findByText("Matematika")).toBeTruthy();
    expect(await cells.findByText("Penilaian Tengah")).toBeTruthy();
    expect(cells.getByText("90 menit")).toBeTruthy();
    expect(cells.getByText("40")).toBeTruthy();
    expect(cells.getByText("123456")).toBeTruthy();
    expect(api.listExams).toHaveBeenCalledWith({ cursor: undefined, limit: 50 });
  });

  it("tanpa exams:create dan exams:delete tidak ada tombol buat dan hapus", async () => {
    setup("exams:view");
    fireEvent.click(await screen.findByRole("button", { name: "Aksi untuk PTS Matematika" }));
    const menu = await screen.findByRole("menu");
    expect(
      within(menu)
        .getAllByRole("menuitem")
        .map((item) => item.textContent),
    ).toEqual(["Buka"]);
    expect(screen.queryByRole("button", { name: "Buat ujian" })).toBeNull();
  });

  it("Pantau hanya untuk pemilik exams:monitor dan menuju halaman monitoring ujian itu", async () => {
    const { unmount } = setup("exams:view");
    await screen.findByRole("link", { name: "PTS Matematika" });
    expect(screen.queryByRole("link", { name: "Pantau PTS Matematika" })).toBeNull();
    unmount();

    setup("exams:view", "exams:monitor");
    const link = await screen.findByRole("link", { name: "Pantau PTS Matematika" });
    expect(link.getAttribute("href")).toBe("/admin/exams/e1/monitoring");
  });

  it("Laporan Pelanggaran hanya untuk pemilik violations:view", async () => {
    const { router } = setup("exams:view", "violations:view");
    fireEvent.click(await screen.findByRole("button", { name: "Aksi untuk PTS Matematika" }));
    fireEvent.click(await screen.findByRole("menuitem", { name: "Laporan Pelanggaran" }));
    await waitFor(() => expect(router.state.location.pathname).toBe("/admin/exams/e1/violations"));
  });

  it("buat ujian membuka form; hapus lewat konfirmasi", async () => {
    const { router } = setup("exams:view", "exams:create", "exams:delete");
    api.deleteExam.mockResolvedValue(undefined);
    fireEvent.click(await screen.findByRole("button", { name: "Aksi untuk PTS Matematika" }));
    fireEvent.click(await screen.findByRole("menuitem", { name: "Hapus" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Hapus PTS Matematika?" });
    fireEvent.click(within(dialog).getByRole("button", { name: "Hapus" }));
    await waitFor(() => expect(api.deleteExam).toHaveBeenCalledWith("e1"));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).toBeNull());

    fireEvent.click(screen.getByRole("button", { name: "Buat ujian" }));
    await waitFor(() => expect(router.state.location.pathname).toBe("/admin/exams/new"));
  });
});
