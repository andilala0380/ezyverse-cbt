import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { I18nextProvider } from "react-i18next";
import { afterEach, describe, expect, it, vi } from "vitest";

import { i18n } from "@/shared/i18n";

import type { Outcome, Participant } from "../api";
import type { BulkAction } from "../bulk";
import { sampleParticipant } from "../test-utils";
import BulkDialog from "./BulkDialog";

const api = vi.hoisted(() => ({ unblockAll: vi.fn(), forceSubmitAll: vi.fn() }));
vi.mock("../api", () => api);

const EXAM = "e1";
const student = (n: number, over: Partial<Participant> = {}) =>
  sampleParticipant({
    student_id: `s${n}`,
    participant_id: `p${n}`,
    name: `Siswa ${n}`,
    status: "berlangsung",
    ...over,
  });
const ANI = student(1, { name: "Ani", answered: 9 });
const BUDI = student(2, { name: "Budi", class_name: "X-2", nisn: "0099" });
const CICI = student(3, { name: "Cici", status: "diblokir", strikes: 5 });
const DODI = student(4, { name: "Dodi", status: "diblokir", strikes: 6 });
const EKA = student(5, { name: "Eka", status: "selesai" });
const EVERYONE = [ANI, BUDI, CICI, DODI, EKA];

function open(action: BulkAction, participants: Participant[] = EVERYONE) {
  const onClose = vi.fn();
  const onChanged = vi.fn();
  const client = new QueryClient();
  const ui = (rows: Participant[]) => (
    <QueryClientProvider client={client}>
      <I18nextProvider i18n={i18n}>
        <BulkDialog
          exam={EXAM}
          action={action}
          participants={rows}
          strikeLimit={5}
          onClose={onClose}
          onChanged={onChanged}
        />
      </I18nextProvider>
    </QueryClientProvider>
  );
  const view = render(ui(participants));
  return { onClose, onChanged, update: (rows: Participant[]) => view.rerender(ui(rows)) };
}

const outcome = (processed: string[], skipped: Outcome["skipped"] = []): Outcome => ({
  processed,
  skipped,
});
const list = () => screen.getByRole("list", { name: "Pilihan siswa" });
const rows = () =>
  within(list())
    .getAllByRole("listitem")
    .map((row) => row.textContent);
const box = (name: RegExp) => screen.getByRole("checkbox", { name });
const checked = (name: RegExp) => box(name).getAttribute("aria-checked");
/** Tombol di kaki dialog; *Tutup* juga ada di pojoknya, sesudah kaki. */
const button = (name: string) =>
  screen.getAllByRole<HTMLButtonElement>("button", { name })[0] as HTMLButtonElement;
const press = (name: string) => fireEvent.click(button(name));

afterEach(() => vi.resetAllMocks());

describe("BulkDialog (PRD PRC-05, PRC-07)", () => {
  it("Paksa Kumpul: hanya yang sedang ujian, dengan persentase, dan belum ada yang terpilih", async () => {
    api.forceSubmitAll.mockResolvedValue(outcome(["p2"]));
    const { onChanged, onClose } = open("force_submit");
    expect(rows()).toEqual(["AniX-1 · Ruang 190% terjawab", "BudiX-2 · Ruang 10% terjawab"]);
    expect(screen.getByText("0 dari 2 terpilih")).toBeTruthy();
    expect(button("Paksa Kumpul").disabled).toBe(true);

    fireEvent.click(box(/^Budi/));
    expect(button("Paksa Kumpul").disabled).toBe(true);
    fireEvent.click(box(/^Saya yakin ingin mengakhiri ujian 1 siswa/));
    press("Paksa Kumpul");
    expect(await screen.findByText("Ujian 1 siswa dikumpulkan.")).toBeTruthy();
    expect(api.forceSubmitAll).toHaveBeenCalledExactlyOnceWith("e1", ["p2"], expect.any(String));
    expect(onChanged).toHaveBeenCalledOnce();
    press("Tutup");
    expect(onClose).toHaveBeenCalledOnce();
  });

  it("pencarian mencakup NISN, kelas, dan ruang; Pilih Semua hanya untuk hasilnya", () => {
    open("force_submit");
    fireEvent.click(box(/^Ani/));
    const find = (value: string) =>
      fireEvent.change(screen.getByRole("searchbox"), { target: { value } });
    for (const text of ["0099", "x-2", " BUDI "]) {
      find(text);
      expect(rows()).toHaveLength(1);
    }
    fireEvent.click(box(/^Saya yakin/));
    fireEvent.click(box(/^Pilih semua hasil \(1\)/));
    // Ani tersembunyi oleh pencarian tetapi tetap terpilih, dan pilihan baru harus diyakini lagi.
    expect(screen.getByText("2 dari 2 terpilih")).toBeTruthy();
    expect(checked(/^Saya yakin ingin mengakhiri ujian 2 siswa/)).toBe("false");
    find("tidak ada");
    expect(screen.getByText("Tidak ada siswa yang cocok dengan pencarian.")).toBeTruthy();
  });

  it("Buka Semua Blokir: semua terpilih; yang dilewati disebut nama dan alasannya", async () => {
    api.unblockAll.mockResolvedValue(outcome(["p3"], [{ id: "p4", reason: "forbidden" }]));
    open("unblock");
    expect(rows()).toEqual([
      "CiciX-1 · Ruang 15 dari 5 pelanggaran",
      "DodiX-1 · Ruang 16 dari 5 pelanggaran",
    ]);
    fireEvent.click(box(/^Saya yakin ingin membuka blokir 2 siswa/));
    press("Buka Blokir");
    expect(await screen.findByText("Blokir 1 siswa dibuka. 1 siswa dilewati.")).toBeTruthy();
    expect(api.unblockAll).toHaveBeenCalledExactlyOnceWith("e1", ["p3", "p4"], expect.any(String));
    const skipped = screen.getByRole("list", { name: "Data yang dilewati" });
    expect(skipped.textContent).toBe("DodiDi luar penugasan Anda.");
  });

  it("siswa yang statusnya berubah hilang dan tidak dikirim; yang baru tidak ikut terpilih", async () => {
    api.unblockAll.mockResolvedValue(outcome(["p4"]));
    const { update } = open("unblock");
    update([
      { ...ANI, status: "diblokir", strikes: 5 },
      BUDI,
      { ...CICI, status: "berlangsung" },
      DODI,
      EKA,
    ]);
    expect(rows().map((row) => row?.slice(0, 3))).toEqual(["Ani", "Dod"]);
    expect([checked(/^Ani/), checked(/^Dodi/)]).toEqual(["false", "true"]);
    fireEvent.click(box(/^Saya yakin/));
    press("Buka Blokir");
    await screen.findByText("Blokir 1 siswa dibuka.");
    expect(api.unblockAll.mock.calls[0]?.[1]).toEqual(["p4"]);

    update([EKA]);
    expect(screen.getByText("Blokir 1 siswa dibuka.")).toBeTruthy();
  });

  it("lebih dari 200 dikirim bertahap; coba lagi melanjutkan dengan kunci yang sama", async () => {
    const many = Array.from({ length: 401 }, (_, n) => student(n));
    api.forceSubmitAll
      .mockImplementationOnce(async (_: string, ids: string[]) => outcome(ids))
      .mockRejectedValueOnce(new TypeError("jaringan"))
      .mockImplementation(async (_: string, ids: string[]) => outcome(ids));
    const { onChanged, onClose } = open("force_submit", many);
    fireEvent.click(box(/^Pilih semua hasil \(401\)/));
    fireEvent.click(box(/^Saya yakin/));
    press("Paksa Kumpul");
    await screen.findByRole("alert");
    expect(screen.getByText(/^Terhenti setelah 200 dari 401 siswa/)).toBeTruthy();
    // Sebagian sudah ditindak, jadi daftar di belakangnya dimuat ulang.
    expect(onChanged).toHaveBeenCalledOnce();
    expect(onClose).not.toHaveBeenCalled();
    press("Coba lagi");
    expect(await screen.findByText("Ujian 401 siswa dikumpulkan.")).toBeTruthy();
    const calls = api.forceSubmitAll.mock.calls as [string, string[], string][];
    expect(calls.map(([, ids]) => ids.length)).toEqual([200, 200, 200, 1]);
    const [first, second, again, last] = calls.map(([, , key]) => key);
    expect(again).toBe(second);
    expect(new Set([first, second, last]).size).toBe(3);
    expect(calls[2]?.[1]).toEqual(calls[1]?.[1]);
  });

  it("menutup ditahan selama permintaan berjalan", async () => {
    let finish: (value: Outcome) => void = () => undefined;
    api.unblockAll.mockReturnValue(new Promise<Outcome>((resolve) => (finish = resolve)));
    const { onClose } = open("unblock");
    fireEvent.click(box(/^Saya yakin/));
    press("Buka Blokir");
    await waitFor(() => expect(button("Tutup").disabled).toBe(true));
    expect(screen.queryByRole("button", { name: "Coba lagi" })).toBeNull();
    fireEvent.keyDown(screen.getByRole("alertdialog"), { key: "Escape" });
    expect(onClose).not.toHaveBeenCalled();
    finish(outcome(["p3", "p4"]));
    expect(await screen.findByText("Blokir 2 siswa dibuka.")).toBeTruthy();
  });

  it("tanpa siswa yang diblokir ada keterangannya", () => {
    open("unblock", [ANI]);
    expect(screen.getByText("Tidak ada siswa yang diblokir.")).toBeTruthy();
    expect(button("Buka Blokir").disabled).toBe(true);
  });
});
