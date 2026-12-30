import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { I18nextProvider } from "react-i18next";
import { afterEach, describe, expect, it, vi } from "vitest";

import { i18n } from "@/shared/i18n";
import { ApiError } from "@/shared/lib/api-client";
import { syncClock } from "@/shared/lib/server-clock";
import { useSession } from "@/shared/lib/session";
import { Toaster } from "@/shared/ui/toast";

import type { DeviceRequest } from "../api";
import { sampleRequest } from "../test-utils";
import { DevicePanel } from "./DevicePanel";

const api = vi.hoisted(() => ({ listPendingDevices: vi.fn(), decideDevices: vi.fn() }));
vi.mock("../api", () => api);

const EXAM = "e1";
const ZONE = "Asia/Jakarta";
const NOW = "2026-12-29T01:00:00Z";
const ANI = sampleRequest({ previous_device_label: "Safari · iOS", ip: "10.0.0.7" });
const BUDI = sampleRequest({ id: "r2", student_name: "Budi", kind: "device_change" });
/** Menunggu 20 menit. */
const CICI = sampleRequest({
  id: "r3",
  student_name: "Cici",
  requested_at: "2026-12-29T00:40:00Z",
});

const refused = (status: number, message: string) =>
  new ApiError(status, { code: "internal", message, details: {} } as never);

/** Server: yang sudah dijawab hilang dari daftar. */
function setup(requests: DeviceRequest[], permissions = ["devices:decide"]) {
  let waiting = requests;
  api.listPendingDevices.mockImplementation(async () => waiting);
  const answer = (skipped: Record<string, string> = {}) =>
    api.decideDevices.mockImplementation(
      async (_: string, { request_ids: ids }: { request_ids: string[] }) => {
        waiting = waiting.filter((row) => !ids.includes(row.id));
        return {
          processed: ids.filter((id) => !skipped[id]),
          skipped: ids.filter((id) => skipped[id]).map((id) => ({ id, reason: skipped[id] })),
        };
      },
    );
  answer();
  useSession.getState().setPermissions(permissions);
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  render(
    <QueryClientProvider client={client}>
      <I18nextProvider i18n={i18n}>
        <Toaster>
          <DevicePanel exam={EXAM} clock={syncClock(NOW)} timeZone={ZONE} />
        </Toaster>
      </I18nextProvider>
    </QueryClientProvider>,
  );
  return { answer };
}

const TITLE = /^Siswa Login di Perangkat Lain/;
const panel = () => screen.findByRole("region", { name: TITLE });
const rows = () =>
  within(screen.getByRole("list", { name: TITLE }))
    .getAllByRole("listitem")
    .map((row) => row.textContent);
const press = (name: string) => fireEvent.click(screen.getByRole("button", { name }));
const box = (name: RegExp) => screen.getByRole("checkbox", { name });
const body = (call: number) => api.decideDevices.mock.calls[call]?.[1];

afterEach(() => {
  vi.resetAllMocks();
  act(() => useSession.getState().setPermissions([]));
});

describe("DevicePanel (PRD PRC-09)", () => {
  it("menampilkan jenis, perangkat, jam tenant, dan tanda menunggu lebih dari 15 menit", async () => {
    setup([ANI, BUDI, CICI]);
    await panel();
    expect(screen.getByRole("heading").textContent).toBe("Siswa Login di Perangkat Lain (3)");
    expect(rows()).toEqual([
      "Ani LestariMinta reset loginX-1 · 07.59Dari Safari · iOS ke Chrome · Android (IP 10.0.0.7)TolakIzinkan",
      "BudiPindah perangkat saat ujianX-1 · 07.59Masuk dari Chrome · AndroidTolakIzinkan",
      "CiciMinta reset loginMenunggu > 15 menitX-1 · 07.40Masuk dari Chrome · AndroidTolakIzinkan",
    ]);
  });

  it("tanpa izin tidak dimuat dan tidak tampil", async () => {
    setup([ANI], ["exams:monitor"]);
    expect(api.listPendingDevices).not.toHaveBeenCalled();
    expect(screen.queryByRole("region", { name: TITLE })).toBeNull();
  });

  it("gagal dimuat dapat diulang", async () => {
    setup([ANI], []);
    api.listPendingDevices.mockRejectedValueOnce(refused(500, "Rusak.")).mockResolvedValue([ANI]);
    act(() => useSession.getState().setPermissions(["devices:decide"]));
    expect((await screen.findByRole("alert")).textContent).toContain("Rusak.");
    press("Coba lagi");
    await panel();
  });

  it("penugasan yang tidak mencakup ujian: panel tidak tampil", async () => {
    setup([ANI], []);
    api.listPendingDevices.mockRejectedValue(refused(403, "Dilarang."));
    act(() => useSession.getState().setPermissions(["devices:decide"]));
    await waitFor(() => expect(api.listPendingDevices).toHaveBeenCalled());
    await act(async () => undefined);
    expect(screen.queryByRole("alert")).toBeNull();
    expect(screen.queryByRole("region", { name: TITLE })).toBeNull();
  });

  it("Izinkan satu siswa, juga yang menunggu lama, lalu fokus tidak hilang", async () => {
    setup([ANI, CICI]);
    await panel();
    const allow = screen.getByRole("button", { name: "Izinkan Cici" });
    allow.focus();
    fireEvent.click(allow);
    expect(
      await screen.findByText(/^Cici diizinkan\. Halaman loginnya masuk otomatis/),
    ).toBeTruthy();
    expect(api.decideDevices).toHaveBeenCalledExactlyOnceWith(
      EXAM,
      { request_ids: ["r3"], approve: true, reason: null },
      expect.any(String),
    );
    await waitFor(() => expect(rows()).toHaveLength(1));
    await waitFor(() => expect(document.activeElement?.tagName).toBe("H2"));
  });

  it("Izinkan yang sudah diputuskan pengawas lain disebut sebabnya", async () => {
    setup([ANI, BUDI]).answer({ r1: "not_pending" });
    await panel();
    press("Izinkan Ani Lestari");
    expect(await screen.findByText("Ani Lestari: Sudah diputuskan pengawas lain.")).toBeTruthy();
    await waitFor(() => expect(rows()).toHaveLength(1));
  });

  it("Tolak satu siswa dengan alasan", async () => {
    setup([ANI, BUDI]);
    await panel();
    press("Tolak Ani Lestari");
    await screen.findByRole("dialog", { name: "Tolak permintaan Ani Lestari?" });
    const reason = screen.getByLabelText("Alasan (opsional)");
    fireEvent.change(reason, { target: { value: "a".repeat(201) } });
    press("Tolak");
    await waitFor(() => expect(reason.getAttribute("aria-invalid")).toBe("true"));
    expect(api.decideDevices).not.toHaveBeenCalled();
    fireEvent.change(reason, { target: { value: " Pakai perangkat lama. " } });
    press("Tolak");
    expect(await screen.findByText("1 permintaan ditolak.")).toBeTruthy();
    expect(body(0)).toEqual({
      request_ids: ["r1"],
      approve: false,
      reason: "Pakai perangkat lama.",
    });
    await waitFor(() =>
      expect(screen.queryByRole("dialog", { name: /^Tolak permintaan/ })).toBeNull(),
    );
  });

  it("Pilih Semua melewati yang lama; Setujui Terpilih menyebut yang dilewati", async () => {
    setup([ANI, BUDI, CICI]).answer({ r2: "not_pending" });
    await panel();
    press("Pilih Banyak");
    fireEvent.click(box(/^Pilih semua hasil \(2\)/));
    expect(screen.getByText("2 dari 3 terpilih")).toBeTruthy();
    expect(box(/^Cici/).getAttribute("aria-checked")).toBe("false");
    // Dipilih sendiri tetap bisa ditolak, tetapi tidak ikut disetujui bersama yang lain.
    fireEvent.click(box(/^Cici/));
    expect(screen.getByRole("button", { name: "Tolak Terpilih (3)" })).toBeTruthy();
    press("Setujui Terpilih (2)");
    const dialog = await screen.findByRole("dialog", { name: "Setujui 2 permintaan?" });
    expect(dialog.textContent).toContain("1 permintaan yang menunggu lebih dari 15 menit dilewati");
    expect(api.decideDevices).not.toHaveBeenCalled();
    press("Setujui");
    const skipped = await screen.findByRole("list", { name: "Data yang dilewati" });
    expect(skipped.textContent).toBe("BudiSudah diputuskan pengawas lain.");
    expect(screen.getByText("1 permintaan disetujui. 1 dilewati.")).toBeTruthy();
    expect(body(0)).toEqual({ request_ids: ["r1", "r2"], approve: true, reason: null });
  });

  it("hanya yang lama terpilih: tidak bisa disetujui massal", async () => {
    setup([ANI, CICI]);
    await panel();
    press("Pilih Banyak");
    fireEvent.click(box(/^Cici/));
    expect(
      screen.getByRole<HTMLButtonElement>("button", { name: "Setujui Terpilih (0)" }).disabled,
    ).toBe(true);
    fireEvent.change(screen.getByRole("searchbox"), { target: { value: "zzz" } });
    expect(screen.getByText("Tidak ada permintaan yang cocok dengan pencarian.")).toBeTruthy();
    // Pilihan yang tersembunyi tetap ada; Batal mengosongkannya.
    expect(screen.getByText("1 dari 2 terpilih")).toBeTruthy();
    press("Batal");
    expect(screen.queryByRole("checkbox")).toBeNull();
  });

  it("lebih dari 200: kiriman ulang memakai kunci yang sama untuk potongan yang gagal", async () => {
    const many = Array.from({ length: 201 }, (_, n) =>
      sampleRequest({ id: `m${n}`, student_name: `Siswa ${n}` }),
    );
    setup(many);
    const accept = api.decideDevices.getMockImplementation();
    await panel();
    press("Pilih Banyak");
    fireEvent.click(box(/^Pilih semua hasil \(201\)/));
    press("Tolak Terpilih (201)");
    await screen.findByRole("dialog", { name: "Tolak 201 permintaan?" });
    api.decideDevices
      .mockImplementationOnce(accept as () => unknown)
      .mockRejectedValueOnce(refused(503, "Server sibuk."));
    press("Tolak");
    expect((await screen.findByRole("alert")).textContent).toBe("Server sibuk.");
    press("Tolak");
    expect(await screen.findByText("201 permintaan ditolak.")).toBeTruthy();
    const calls = api.decideDevices.mock.calls;
    expect(calls.map(([, sent]) => sent.request_ids.length)).toEqual([200, 1, 1]);
    expect(calls[2]?.[2]).toBe(calls[1]?.[2]);
    expect(calls[1]?.[2]).not.toBe(calls[0]?.[2]);
  });
});
