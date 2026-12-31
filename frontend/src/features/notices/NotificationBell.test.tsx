import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { I18nextProvider } from "react-i18next";
import { MemoryRouter, useLocation } from "react-router";
import { afterEach, describe, expect, it, vi } from "vitest";

import { i18n } from "@/shared/i18n";
import "@/shared/i18n/staff";
import { ApiError } from "@/shared/lib/api-client";
import { RealtimeContext, type ServerEvent } from "@/shared/lib/realtime";
import { useSession } from "@/shared/lib/session";
import type { WsClient } from "@/shared/lib/ws-client";

import type { Notification, NotificationPage } from "./api";
import { NotificationBell } from "./NotificationBell";
import { deviceEvent, systemEvent, violationEvent } from "./test-utils";

const api = vi.hoisted(() => ({ listNotifications: vi.fn(), markNotificationsRead: vi.fn() }));
vi.mock("./api", () => api);

const START = ["/admin"];
const ZONE = "Asia/Jakarta";

function entry(id: string, over: Partial<Notification> = {}): Notification {
  return {
    id,
    created_at: "2026-12-31T01:30:00Z",
    read: false,
    exam_id: "e1",
    exam_title: "PAS Matematika",
    student_id: "s1",
    student_name: "Ani Lestari",
    class_name: "X-1",
    kind: "violation",
    data: { type: "tab_hidden", strikes: 2, strike_limit: 5, blocked: false },
    ...over,
  } as Notification;
}
const page = (
  items: Notification[],
  unread: number,
  next_cursor: string | null = null,
): NotificationPage => ({ items, unread, next_cursor });

function setup(permissions = ["exams:monitor"]) {
  act(() => useSession.getState().setPermissions(permissions));
  let emit: (event: ServerEvent) => void = () => undefined;
  let resync: (reconnected: boolean) => void = () => undefined;
  const client = {
    listen: (onEvent: typeof emit, onResync: typeof resync) => {
      emit = onEvent;
      resync = onResync;
      return () => undefined;
    },
  } as unknown as WsClient;
  render(
    <QueryClientProvider
      client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}
    >
      <I18nextProvider i18n={i18n}>
        <MemoryRouter initialEntries={START}>
          <RealtimeContext value={client}>
            <NotificationBell timeZone={ZONE} />
            <Where />
          </RealtimeContext>
        </MemoryRouter>
      </I18nextProvider>
    </QueryClientProvider>,
  );
  return {
    emit: (...events: ServerEvent[]) => act(() => events.forEach((event) => emit(event))),
    resync: (reconnected: boolean) => act(() => resync(reconnected)),
  };
}
function Where() {
  return <output>{useLocation().pathname}</output>;
}

const bell = (name: string) => screen.findByRole("button", { name });
const open = async (name: string) => fireEvent.click(await bell(name));
const rows = () =>
  within(screen.getByRole("region", { name: "Notifikasi" }))
    .getAllByRole("listitem")
    .map((row) => row.textContent);

afterEach(() => {
  vi.useRealTimers();
  vi.resetAllMocks();
  act(() => useSession.getState().setPermissions([]));
});

describe("NotificationBell (PRD NTF-05)", () => {
  it("menampilkan tiap jenis, dan membukanya menandai sampai yang terbaru", async () => {
    api.listNotifications.mockResolvedValue(
      page(
        [
          entry("n4", {
            data: { type: "tab_hidden", strikes: 5, strike_limit: 5, blocked: true },
          } as never),
          entry("n3", {
            kind: "device_event",
            exam_id: null,
            exam_title: null,
            data: { kind: "account_in_use" },
          } as never),
          entry("n2", {
            read: true,
            student_name: null,
            class_name: null,
            kind: "system_notice",
            data: { kind: "auto_submit", count: 188 },
          } as never),
        ],
        2,
      ),
    );
    api.markNotificationsRead.mockResolvedValue(undefined);
    setup();
    await open("Buka notifikasi, 2 belum dibaca");
    expect(rows()).toEqual([
      expect.stringMatching(
        /^Ani Lestari · X-1BaruBerpindah tab atau aplikasi · ke-5 dari maks\. 5Ujian diblokir\.PAS Matematika · .*08\.30$/,
      ),
      expect.stringMatching(/^Ani Lestari · X-1BaruLogin ditolak: .*08\.30$/),
      expect.stringMatching(/^Tindakan Sistem188 ujian dikumpulkan otomatis\.PAS Matematika/),
    ]);
    expect(api.markNotificationsRead.mock.calls[0]?.[0]).toBe("n4");
    // Tandanya hilang dari tombol, tetapi entri baru tetap bertanda selama panel terbuka.
    api.listNotifications.mockResolvedValue(page([entry("n4", { read: true })], 0));
    await waitFor(() => expect(screen.queryByText("2")).toBeNull());
    expect(rows()[0]).toContain("Baru");
  });

  it("tautan hanya untuk entri berujian dan pemegang exams:monitor, lalu panel tertutup", async () => {
    const items = [entry("n2"), entry("n1", { exam_id: null, exam_title: null })];
    api.listNotifications.mockResolvedValue(page(items, 0));
    setup();
    await open("Buka notifikasi");
    const links = screen.getAllByRole("link");
    expect(links).toHaveLength(1);
    fireEvent.click(links[0] as HTMLElement);
    expect(screen.getByText("/admin/exams/e1/monitoring")).toBeTruthy();
    await waitFor(() => expect(screen.queryByRole("region", { name: "Notifikasi" })).toBeNull());
    // Semua sudah dibaca: tidak ada yang ditulis.
    expect(api.markNotificationsRead).not.toHaveBeenCalled();
  });

  it("tanpa exams:monitor tidak ada tautan", async () => {
    api.listNotifications.mockResolvedValue(page([entry("n1", { read: true })], 0));
    setup([]);
    await open("Buka notifikasi");
    expect(rows()).toHaveLength(1);
    expect(screen.queryByRole("link")).toBeNull();
  });

  it("Muat lagi melanjutkan dari cursor; yang baru tetap bertanda di halaman berikutnya", async () => {
    api.listNotifications.mockImplementation(async (cursor: string | null) =>
      cursor === "c1"
        ? page([entry("n1", { read: true }), entry("n0", { read: true })], 0)
        : page([entry("n2")], 2, "c1"),
    );
    // Penandaan belum dijawab, sehingga daftarnya tidak dimuat ulang di tengah tes.
    api.markNotificationsRead.mockReturnValue(new Promise(() => undefined));
    setup();
    await open("Buka notifikasi, 2 belum dibaca");
    fireEvent.click(screen.getByRole("button", { name: "Muat lagi" }));
    await waitFor(() => expect(rows()).toHaveLength(3));
    expect(rows().map((text) => text?.includes("Baru"))).toEqual([true, true, false]);
    expect(screen.queryByRole("button", { name: "Muat lagi" })).toBeNull();
  });

  it("lebih dari 99 ditulis 99+", async () => {
    api.listNotifications.mockResolvedValue(page([entry("n1")], 100));
    setup();
    expect((await bell("Buka notifikasi, Lebih dari 99 belum dibaca")).textContent).toBe("99+");
  });

  it("kosong dan gagal dimuat", async () => {
    api.listNotifications.mockRejectedValueOnce(
      new ApiError(500, { code: "internal", message: "Rusak.", details: {} } as never),
    );
    api.listNotifications.mockResolvedValue(page([], 0));
    setup();
    await open("Buka notifikasi");
    expect((await screen.findByRole("alert")).textContent).toBe("Notifikasi gagal dimuat. Rusak.");
    fireEvent.click(screen.getByRole("button", { name: "Coba lagi" }));
    expect(await screen.findByText(/^Belum ada notifikasi\./)).toBeTruthy();
  });

  it("tanpa peran staf aktif loncengnya tidak ada", async () => {
    api.listNotifications.mockRejectedValue(
      new ApiError(403, { code: "forbidden", message: "Dilarang.", details: {} } as never),
    );
    setup();
    await waitFor(() => expect(screen.queryByRole("button")).toBeNull());
  });
});

it("200 pelanggaran beruntun dimuat ulang paling sering sekali per 10 detik", async () => {
  vi.useFakeTimers();
  api.listNotifications.mockResolvedValue(page([], 0));
  const { emit, resync } = setup();
  const loads = () => api.listNotifications.mock.calls.length;
  await act(() => vi.advanceTimersByTimeAsync(0));
  expect(loads()).toBe(1);
  for (let index = 0; index < 200; index++) {
    emit(violationEvent());
    await act(() => vi.advanceTimersByTimeAsync(45));
  }
  expect(loads()).toBe(2);
  // Kejadian terakhir tidak terlewat.
  await act(() => vi.advanceTimersByTimeAsync(30_000));
  expect(loads()).toBe(3);

  emit({ type: "device_event", data: { kind: "decided", exam_id: "e1", student_ids: ["s1"] } });
  emit({ type: "participant_status", data: {} });
  resync(false);
  await act(() => vi.advanceTimersByTimeAsync(30_000));
  expect(loads()).toBe(3);
  emit(deviceEvent("switched"), systemEvent(1));
  await act(() => vi.advanceTimersByTimeAsync(30_000));
  expect(loads()).toBe(5);
  resync(true);
  await act(() => vi.advanceTimersByTimeAsync(30_000));
  expect(loads()).toBe(6);
});
