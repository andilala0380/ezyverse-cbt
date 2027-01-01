import { fireEvent, screen, waitFor, within } from "@testing-library/react";
import { act } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { useSession } from "@/shared/lib/session";
import "@/shared/i18n/staff";

import { renderWithProviders } from "../../../test/render";

import { PoliciesTab } from "./PoliciesTab";

const api = vi.hoisted(() => ({
  listPolicies: vi.fn(),
  setPolicyMode: vi.fn(),
  listDivergences: vi.fn(),
  getProctorScope: vi.fn(),
  setProctorScope: vi.fn(),
  listScopeExams: vi.fn(),
}));
vi.mock("../api", () => api);
// Listbox Base UI tidak dapat dibuka di jsdom; `<select>` bawaan memakai props yang sama.
vi.mock("@/shared/ui/option-select", () => ({
  OptionSelect: ({
    id,
    label,
    options,
    value,
    onChange,
    disabled,
  }: {
    id?: string;
    label?: string;
    options: { value: string; label: string }[];
    value: string | null;
    onChange: (value: string) => void;
    disabled?: boolean;
  }) => (
    <select
      id={id}
      aria-label={label}
      value={value ?? ""}
      disabled={disabled}
      onChange={(event) => onChange(event.target.value)}
    >
      <option value="" />
      {options.map((option) => (
        <option key={option.value} value={option.value}>
          {option.label}
        </option>
      ))}
    </select>
  ),
}));

const ALL = ["access:manage", "access:review", "settings:view", "settings:security", "exams:view"];
const denied = (id: string, username: string, action: string, shadow = "deny") => ({
  id,
  created_at: "2027-01-01T01:00:00Z",
  user: { id: `u-${username}`, username },
  action,
  resource_type: "Exam",
  resource_id: "e1",
  enforce_decision: "allow",
  shadow_decision: shadow,
  policy_ids: ["ABAC-05"],
});

const policy = (id: string, mode: string, locked = false) => ({
  id,
  mode,
  default_mode: locked ? "enforce" : "shadow",
  locked,
});

async function open(mode = "shadow", scope = "all_exams", permissions = ALL) {
  api.listPolicies.mockResolvedValue([
    policy("ABAC-01", "enforce", true),
    policy("ABAC-05", mode),
    policy("ABAC-06", "shadow"),
  ]);
  api.getProctorScope.mockResolvedValue(scope);
  act(() => useSession.getState().setPermissions(permissions));
  renderWithProviders(<PoliciesTab timeZone={WITA} />);
  await screen.findByText("Hanya data sekolah sendiri");
}

const select = (name: string) => screen.getByRole<HTMLSelectElement>("combobox", { name });
const pick = (name: string, value: string) => fireEvent.change(select(name), { target: { value } });
const WITA = "Asia/Makassar";
const SCOPE = "Cakupan pengawas";
const MODE = "Mode ABAC-05";

beforeEach(() => {
  api.setPolicyMode.mockResolvedValue(policy("ABAC-05", "enforce"));
  api.setProctorScope.mockImplementation((scope: unknown) => Promise.resolve(scope));
  api.listScopeExams.mockResolvedValue([{ id: "e1", title: "PAS Matematika" }]);
  api.listDivergences.mockResolvedValue({
    items: [
      denied("d1", "budi", "exams:monitor"),
      denied("d2", "budi", "violations:view"),
      denied("d3", "budi", "exams:monitor"),
      denied("d4", "sari", "exams:monitor", "allow"),
    ],
    next_cursor: null,
  });
});

afterEach(() => {
  act(() => useSession.getState().clear());
  vi.resetAllMocks();
});

describe("PoliciesTab (PRD 3.8, ADR-0037)", () => {
  it("menegakkan menampilkan akses yang akan ditolak dan baru disimpan setelah dikonfirmasi", async () => {
    await open("shadow", "assigned_only");
    expect(screen.queryByRole("combobox", { name: "Mode ABAC-01" })).toBe(null);

    pick(MODE, "enforce");
    const dialog = await screen.findByRole("alertdialog", { name: "Tegakkan ABAC-05?" });
    // Yang tetap diizinkan bila ditegakkan tidak disebut.
    const users = await within(dialog).findAllByRole("listitem");
    expect(users.map((item) => item.textContent)).toEqual(["budi: exams:monitor, violations:view"]);
    expect(within(dialog).getByText(/selama satu periode ujian/)).toBeTruthy();
    expect(within(dialog).queryByText(/masih Semua ujian/)).toBe(null);
    expect(api.listDivergences).toHaveBeenCalledWith(
      expect.objectContaining({ policy_id: "ABAC-05" }),
    );
    expect(api.setPolicyMode).not.toHaveBeenCalled();

    fireEvent.click(within(dialog).getByRole("button", { name: "Tegakkan" }));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).toBe(null));
    expect(api.setPolicyMode).toHaveBeenCalledExactlyOnceWith("ABAC-05", "enforce");
  });

  it("konfirmasi tertutup selama catatan belum termuat dan menyebut cakupan Semua ujian", async () => {
    await open();
    api.listDivergences.mockRejectedValue(new Error("putus"));
    pick(MODE, "enforce");
    const dialog = await screen.findByRole("alertdialog");
    await within(dialog).findByRole("button", { name: "Coba lagi" });
    expect(within(dialog).getByText(/masih Semua ujian/)).toBeTruthy();
    const confirm = within(dialog).getByRole<HTMLButtonElement>("button", { name: "Tegakkan" });
    expect(confirm.disabled).toBe(true);
  });

  it("mode selain Ditegakkan langsung disimpan", async () => {
    await open("enforce", "assigned_only");
    pick(MODE, "shadow");
    await waitFor(() => expect(api.setPolicyMode).toHaveBeenCalledWith("ABAC-05", "shadow"));
    expect(screen.queryByRole("alertdialog")).toBe(null);
  });

  it.each([
    ["shadow", "all_exams", /dapat mengawasi semua ujian/],
    ["shadow", "assigned_only", /hanya dicatat/],
    ["off", "assigned_only", /tidak dicatat/],
    ["enforce", "assigned_only", /^Ditegakkan:/],
  ])("ABAC-05 %s dengan %s menyebut keadaan sebenarnya", async (mode, scope, text) => {
    await open(mode, scope);
    expect(await screen.findByText(text)).toBeTruthy();
  });

  it("membatasi pengawas minta konfirmasi hanya bila ABAC-05 sudah ditegakkan", async () => {
    await open("enforce");
    await waitFor(() => expect(select(SCOPE).disabled).toBe(false));
    pick(SCOPE, "assigned_only");
    const dialog = await screen.findByRole("alertdialog");
    expect(api.setProctorScope).not.toHaveBeenCalled();
    fireEvent.click(within(dialog).getByRole("button", { name: "Batasi sekarang" }));
    await waitFor(() => expect(api.setProctorScope.mock.calls[0]?.[0]).toBe("assigned_only"));
  });

  it("membatasi pengawas langsung disimpan selama ABAC-05 dicatat saja", async () => {
    await open();
    await waitFor(() => expect(select(SCOPE).disabled).toBe(false));
    pick(SCOPE, "assigned_only");
    await waitFor(() => expect(api.setProctorScope.mock.calls[0]?.[0]).toBe("assigned_only"));
    expect(screen.queryByRole("alertdialog")).toBe(null);
  });

  it("catatan menyebut ujiannya dan dapat disaring per kebijakan", async () => {
    await open();
    const table = screen.getByRole("region", { name: "Akses yang akan ditolak" });
    expect((await within(table).findAllByText("Ujian · PAS Matematika")).length).toBe(4);
    // Zona waktu sekolah (WITA), bukan perangkat.
    expect(within(table).getAllByText(/09\.00/).length).toBe(4);
    pick("Kebijakan", "ABAC-06");
    await waitFor(() =>
      expect(api.listDivergences).toHaveBeenLastCalledWith(
        expect.objectContaining({ policy_id: "ABAC-06" }),
      ),
    );
  });

  it("tanpa izin pengaturan dan tinjauan hanya menampilkan mode", async () => {
    await open("shadow", "all_exams", ["access:manage"]);
    expect(screen.queryByText(SCOPE)).toBe(null);
    expect(screen.queryByText("Akses yang akan ditolak")).toBe(null);
    expect(api.getProctorScope).not.toHaveBeenCalled();
    expect(api.listDivergences).not.toHaveBeenCalled();
  });
});
