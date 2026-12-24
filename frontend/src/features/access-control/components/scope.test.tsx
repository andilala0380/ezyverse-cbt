import { act, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { useSession } from "@/shared/lib/session";

import { renderWithProviders } from "../../../test/render";

import { ScopeLabel } from "./scope";

const api = vi.hoisted(() => ({
  listScopeExams: vi.fn(),
  listScopeClasses: vi.fn(),
  listScopeSubjects: vi.fn(),
  listScopeRooms: vi.fn(),
}));
vi.mock("../api", () => api);

const GONE = "0193a000-0000-7000-8000-00000000dead";
const SCOPES = {
  session: { type: "exam_session", exam_id: "e1", session_slot_id: "slot2" },
  room: { type: "exam_room", exam_id: "e1", room_id: "r3" },
  subject: { type: "subject", subject_id: "s1" },
  gone: { type: "class", class_id: GONE },
  tenant: { type: "tenant" },
  exam: { type: "exam", exam_id: "e1" },
};

beforeEach(() => {
  act(() => useSession.getState().clear());
  api.listScopeExams.mockResolvedValue([
    {
      id: "e1",
      title: "PAS Matematika",
      session_windows: [{ session_slot_id: "slot2", session_slot_name: "Sesi 2" }],
    },
  ]);
  api.listScopeRooms.mockResolvedValue([{ id: "r3", name: "Ruang 3" }]);
  api.listScopeClasses.mockResolvedValue([{ id: "c1", class_code: "X-1" }]);
  api.listScopeSubjects.mockResolvedValue([{ id: "s1", code: "MTK", name: "Matematika" }]);
});
afterEach(() => vi.clearAllMocks());

describe("ScopeLabel (Q-140)", () => {
  it("menampilkan nama rujukan dari daftar yang dimuat, dan UUID bila tidak ditemukan", async () => {
    act(() => useSession.getState().setPermissions(["exams:view", "master:view"]));
    const { container } = renderWithProviders(
      <>
        <ScopeLabel scope={SCOPES.session} />
        <ScopeLabel scope={SCOPES.room} />
        <ScopeLabel scope={SCOPES.subject} />
        <ScopeLabel scope={SCOPES.gone} />
        <ScopeLabel scope={SCOPES.tenant} />
      </>,
    );
    await waitFor(() =>
      expect(container.textContent).toContain("Sesi ujian· PAS Matematika· Sesi 2"),
    );
    expect(container.textContent).toContain("Ruang ujian· PAS Matematika· Ruang 3");
    expect(container.textContent).toContain("Mata pelajaran· MTK — Matematika");
    expect(screen.getByText(GONE).className).toContain("font-mono");
    expect(container.textContent).toContain("Seluruh sekolah");
    // Daftar yang tidak dibutuhkan label tidak dimuat.
    expect(api.listScopeClasses).toHaveBeenCalledTimes(1);
  });

  it("tanpa izin lihat, daftar tidak dimuat dan UUID yang tampil", () => {
    renderWithProviders(<ScopeLabel scope={SCOPES.exam} />);
    expect(screen.getByText("e1").className).toContain("font-mono");
    expect(api.listScopeExams).not.toHaveBeenCalled();
  });
});
