import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { I18nextProvider } from "react-i18next";
import { MemoryRouter, useLocation } from "react-router";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { i18n } from "@/shared/i18n";
import "@/shared/i18n/staff";
import { ApiError } from "@/shared/lib/api-client";
import { RealtimeContext, type ServerEvent } from "@/shared/lib/realtime";
import { useSession } from "@/shared/lib/session";
import type { WsClient } from "@/shared/lib/ws-client";
import { Toaster } from "@/shared/ui/toast";

import { StaffNotices } from "./StaffNotices";
import { deviceEvent, systemEvent, violationEvent } from "./test-utils";

const mocks = vi.hoisted(() => ({ endStudentSession: vi.fn(), playChime: vi.fn() }));
vi.mock("./api", () => ({ endStudentSession: mocks.endStudentSession }));
vi.mock("@/shared/lib/chime", () => ({ playChime: mocks.playChime }));

const START = ["/admin"];
const ALL = ["exams:monitor", "students:end_session"];

function setup(permissions = ALL, { phone = false } = {}) {
  window.matchMedia = ((query: string) => ({
    matches: phone && query.includes("639px"),
    addEventListener: () => undefined,
    removeEventListener: () => undefined,
  })) as unknown as typeof window.matchMedia;
  useSession.getState().setPermissions(permissions);
  let emit: (event: ServerEvent) => void = () => undefined;
  const client = {
    listen: (onEvent: typeof emit) => {
      emit = onEvent;
      return () => undefined;
    },
  } as unknown as WsClient;
  render(
    <QueryClientProvider client={new QueryClient()}>
      <I18nextProvider i18n={i18n}>
        <MemoryRouter initialEntries={START}>
          <Toaster>
            <RealtimeContext value={client}>
              <StaffNotices />
              <Where />
            </RealtimeContext>
          </Toaster>
        </MemoryRouter>
      </I18nextProvider>
    </QueryClientProvider>,
  );
  return (...events: ServerEvent[]) => act(() => events.forEach((event) => emit(event)));
}
function Where() {
  return <output>{useLocation().pathname}</output>;
}

const wave = (total: number, over: (index: number) => Record<string, unknown> = () => ({})) =>
  Array.from({ length: total }, (_, index) =>
    violationEvent({ student_id: `s${index}`, student_name: `Siswa ${index}`, ...over(index) }),
  );
const cards = () =>
  within(screen.getByRole("list", { name: "Pelanggaran" }))
    .getAllByRole("listitem")
    .map((card) => card.textContent);
const press = (name: string) => fireEvent.click(screen.getByRole("button", { name }));
const tick = (ms: number) => act(() => vi.advanceTimersByTime(ms));
const spoken = () => document.querySelector("[aria-live=polite].sr-only")?.textContent;

beforeEach(() => vi.useFakeTimers());
afterEach(() => {
  vi.useRealTimers();
  vi.resetAllMocks();
  act(() => useSession.getState().setPermissions([]));
});

describe("pelanggaran (PRD NTF-01, NTF-02)", () => {
  it("nama yang mudah dipahami dan ke-n dari maks, lalu hilang setelah 7 detik", () => {
    const emit = setup();
    emit(violationEvent({ strikes: 2 }));
    expect(cards()).toEqual([
      "Ani Lestari · X-1Berpindah tab atau aplikasi · ke-2 dari maks. 5PAS Matematika",
    ]);
    tick(6_500);
    expect(cards()).toHaveLength(1);
    tick(1_000);
    expect(screen.queryByRole("region", { name: "Kartu notifikasi" })).toBeNull();
  });

  it("200 siswa: paling banyak 4 kartu, yang diblokir didahulukan, bunyi sekali", () => {
    const emit = setup();
    emit(...wave(200, (index) => ({ blocked: index === 0 || index === 7 })));
    expect(cards().map((text) => /^Siswa \d+/.exec(text ?? "")?.[0])).toEqual([
      "Siswa 7",
      "Siswa 0",
      "Siswa 199",
      "Siswa 198",
    ]);
    expect(screen.getByText("+196 lainnya")).toBeTruthy();
    expect(mocks.playChime).toHaveBeenCalledOnce();
    tick(3_000);
    expect(spoken()).toBe("200 notifikasi baru. Terbaru: Siswa 199: Berpindah tab atau aplikasi.");
    tick(5_000);
    expect(spoken()).toBe("");
    expect(cards()).toHaveLength(2);
    press("Tutup semua");
    expect(screen.queryByRole("list", { name: "Pelanggaran" })).toBeNull();
  });

  it("ponsel hanya satu kartu", () => {
    const emit = setup(ALL, { phone: true });
    emit(...wave(3));
    expect(cards()).toHaveLength(1);
    expect(screen.getByText("+2 lainnya")).toBeTruthy();
  });

  it("diblokir: tautan membuka Live Monitoring ujian itu dan menutup kartunya", () => {
    const emit = setup();
    emit(violationEvent({ blocked: true }));
    tick(60_000);
    fireEvent.click(screen.getByRole("link", { name: "Buka blokir di Live Monitoring" }));
    expect(screen.getByText("/admin/exams/e1/monitoring")).toBeTruthy();
    expect(screen.queryByRole("list", { name: "Pelanggaran" })).toBeNull();
  });

  it("tanpa izin memantau tidak ada tautan", () => {
    const emit = setup([]);
    emit(violationEvent({ blocked: true }), deviceEvent("reset_requested"), systemEvent(3));
    expect(screen.getByText("Ujian diblokir.")).toBeTruthy();
    expect(screen.queryByRole("link")).toBeNull();
  });

  it("menutup satu kartu memindahkan fokus ke wadahnya", () => {
    const emit = setup();
    emit(...wave(2));
    press("Tutup notifikasi Siswa 1");
    expect(cards()).toHaveLength(1);
    expect(document.activeElement).toBe(screen.getByRole("region", { name: "Kartu notifikasi" }));
  });
});

it("bunyi berikutnya paling cepat 10 detik kemudian; pindah perangkat dan sistem diam", () => {
  const emit = setup();
  emit(systemEvent(1), deviceEvent("switched"));
  expect(mocks.playChime).not.toHaveBeenCalled();
  emit(deviceEvent("reset_requested"));
  tick(9_900);
  emit(violationEvent());
  expect(mocks.playChime).toHaveBeenCalledOnce();
  tick(100);
  emit(violationEvent());
  expect(mocks.playChime).toHaveBeenCalledTimes(2);
});

it("Tindakan Sistem menyebut jumlah dan ujiannya (PRD NTF-04)", () => {
  const emit = setup();
  emit(systemEvent(188));
  tick(60_000);
  expect(screen.getByText("188 ujian dikumpulkan otomatis.")).toBeTruthy();
  press("Tutup notifikasi PAS Matematika");
  expect(screen.queryByText("Tindakan Sistem")).toBeNull();
});

it("pelanggaran paling atas, lalu perangkat, lalu Tindakan Sistem", () => {
  const emit = setup();
  emit(systemEvent(1), deviceEvent("reset_requested"), violationEvent({ blocked: true }));
  const text = screen.getByRole("region", { name: "Kartu notifikasi" }).textContent ?? "";
  const order = ["Ujian diblokir.", "Minta reset login", "Tindakan Sistem"].map((part) =>
    text.indexOf(part),
  );
  expect(order).toEqual([...order].sort((a, b) => a - b));
  expect(order[0]).toBeGreaterThan(-1);
});

describe("perangkat (PRD NTF-03, AUTH-07)", () => {
  it("permintaan bertahan sampai diputuskan pengawas mana pun", () => {
    const emit = setup();
    emit(deviceEvent("reset_requested", { previous_device_label: "Safari · iOS" }));
    tick(120_000);
    const row = within(screen.getByRole("list", { name: "Perangkat siswa (1)" }));
    expect(row.getByText("Minta reset login")).toBeTruthy();
    expect(row.getByText("Dari Safari · iOS ke Chrome · Android")).toBeTruthy();
    expect(row.queryByRole("button", { name: /^Keluarkan sesi lama/ })).toBeNull();
    emit({ type: "device_event", data: { kind: "decided", exam_id: "e1", student_ids: ["s1"] } });
    expect(screen.queryByRole("list", { name: /^Perangkat siswa/ })).toBeNull();
  });

  it("Keluarkan sesi lama lewat konfirmasi; galat tampil di dialognya", async () => {
    vi.useRealTimers();
    mocks.endStudentSession
      .mockRejectedValueOnce(
        new ApiError(404, { code: "not_found", message: "Tidak ada.", details: {} } as never),
      )
      .mockResolvedValue(undefined);
    const emit = setup();
    emit(deviceEvent("account_in_use", { exam_id: null }));
    expect(screen.queryByRole("link")).toBeNull();
    press("Keluarkan sesi lama Ani Lestari");
    await screen.findByRole("alertdialog", { name: "Keluarkan sesi lama Ani Lestari?" });
    expect(mocks.endStudentSession).not.toHaveBeenCalled();
    press("Keluarkan sesi lama");
    expect((await screen.findByRole("alert")).textContent).toBeTruthy();
    press("Keluarkan sesi lama");
    expect(await screen.findByText("Sesi lama diakhiri. Siswa dapat masuk kembali.")).toBeTruthy();
    expect(mocks.endStudentSession).toHaveBeenLastCalledWith("s1");
    await waitFor(() =>
      expect(screen.queryByRole("list", { name: /^Perangkat siswa/ })).toBeNull(),
    );
  });

  it("tanpa students:end_session tombolnya tidak ada", () => {
    const emit = setup(["exams:monitor"]);
    emit(deviceEvent("account_in_use"));
    expect(screen.getByText(/^Login ditolak/)).toBeTruthy();
    expect(screen.queryByRole("button", { name: /^Keluarkan sesi lama/ })).toBeNull();
  });
});
