import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { I18nextProvider } from "react-i18next";
import { MemoryRouter, Route, Routes } from "react-router";
import { afterEach, describe, expect, it, vi } from "vitest";

import { i18n } from "@/shared/i18n";
import { ApiError } from "@/shared/lib/api-client";
import { examStaffTopic, RealtimeContext, wsCodec } from "@/shared/lib/realtime";
import { useSession } from "@/shared/lib/session";
import { WsClient } from "@/shared/lib/ws-client";

import { FakeSocket } from "../../../test/fake-socket";
import { sampleParticipant, sampleRequest, sampleResponse } from "../test-utils";
import MonitoringPage from "./MonitoringPage";

const api = vi.hoisted(() => ({
  listParticipants: vi.fn(),
  getExamTitle: vi.fn(),
  getAnswers: vi.fn(),
  extendTime: vi.fn(),
  warn: vi.fn(),
  reopen: vi.fn(),
  unblock: vi.fn(),
  forceSubmit: vi.fn(),
  kick: vi.fn(),
  unblockAll: vi.fn(),
  forceSubmitAll: vi.fn(),
  listPendingDevices: vi.fn(),
  decideDevices: vi.fn(),
}));
vi.mock("../api", () => api);

const TOPIC = examStaffTopic("e1");
const HISTORY = ["/admin/exams/e1/monitoring"];
const later = (minutes: number) =>
  new Date(Date.parse("2026-12-29T01:00:00Z") + minutes * 60_000).toISOString();

const ANI = sampleParticipant();
const BUDI = sampleParticipant({
  student_id: "s2",
  participant_id: "p2",
  name: "Budi Santoso",
  username: "budi",
  class_id: "k2",
  class_name: "X-2",
  status: "berlangsung",
  deadline: later(43),
  answered: 3,
  doubtful: 1,
});

function setup() {
  api.getExamTitle.mockResolvedValue("PTS Matematika");
  const sockets: FakeSocket[] = [];
  const socket = new WsClient({
    codec: wsCodec,
    connectUrl: async () => "wss://sekolah.test/ws?ticket=t",
    createSocket: (url) => {
      const created = new FakeSocket(url);
      sockets.push(created);
      return created;
    },
  });
  socket.start();
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  const view = render(
    <QueryClientProvider client={client}>
      <I18nextProvider i18n={i18n}>
        <RealtimeContext value={socket}>
          <MemoryRouter initialEntries={HISTORY}>
            <Routes>
              <Route path="/admin/exams/:id/monitoring" element={<MonitoringPage />} />
            </Routes>
          </MemoryRouter>
        </RealtimeContext>
      </I18nextProvider>
    </QueryClientProvider>,
  );
  let seq = 0;
  const subscribe = async () => {
    await waitFor(() => expect(sockets).toHaveLength(1));
    await act(async () => {
      sockets[0]?.open();
      sockets[0]?.receive({ type: "subscribed", topic: TOPIC, data: {} });
    });
  };
  const emit = (type: string, data: object, numbered = true) =>
    act(async () => {
      sockets[0]?.receive({ type, topic: TOPIC, seq: numbered ? ++seq : null, data });
    });
  return { ...view, client, socket, subscribe, emit };
}

/** Angka kartu, urut seperti di layar. */
function cards(): string {
  const group = screen.getByRole("group", { name: "Saring status" });
  return within(group)
    .getAllByRole("button")
    .map((card) => card.lastElementChild?.textContent)
    .join(" ");
}

const names = () =>
  within(screen.getByRole("list", { name: "Live Monitoring" }))
    .getAllByRole("listitem")
    .map((item) => item.querySelector("p")?.textContent);

const openMenu = async (name: string) => {
  fireEvent.click(screen.getByRole("button", { name: `Aksi ${name}` }));
  return await screen.findByRole("menu");
};

afterEach(() => {
  vi.clearAllMocks();
  useSession.getState().setPermissions([]);
});

describe("MonitoringPage (PRD PRC-01)", () => {
  it("menampilkan kartu dan peserta, lalu mengikuti event tanpa muat ulang", async () => {
    api.listParticipants.mockResolvedValue(sampleResponse([ANI, BUDI]));
    const page = setup();
    expect(await screen.findByText("PTS Matematika")).toBeTruthy();
    // Tampil sebelum WebSocket tersambung.
    await waitFor(() => expect(cards()).toBe("2 1 0 1 0 0"));
    expect(names()).toEqual(["Ani Lestari", "Budi Santoso"]);
    expect(screen.getByText("3 dari 10 soal")).toBeTruthy();
    expect(screen.getByText("1 ragu-ragu")).toBeTruthy();
    expect(screen.getByText("43 menit")).toBeTruthy();
    await page.subscribe();
    await waitFor(() => expect(api.listParticipants).toHaveBeenCalledTimes(2));

    await page.emit("participant_status", {
      student_id: "s1",
      participant_id: null,
      status: "sudah_login",
    });
    await waitFor(() => expect(cards()).toBe("2 0 1 1 0 0"));
    await page.emit(
      "progress_batch",
      { participants: [{ participant_id: "p2", student_id: "s2", answered: 5, doubtful: 0 }] },
      false,
    );
    expect(await screen.findByText("5 dari 10 soal")).toBeTruthy();
    expect(screen.queryByText("1 ragu-ragu")).toBeNull();
    await page.emit("violation", { student_id: "s2", participant_id: "p2", strikes: 5 });
    await page.emit("participant_status", {
      student_id: "s2",
      participant_id: "p2",
      status: "diblokir",
    });
    await waitFor(() => expect(cards()).toBe("2 0 1 0 1 0"));
    expect(screen.getByText("5 dari 5 pelanggaran")).toBeTruthy();
    await page.emit("participant_status", {
      student_id: "s2",
      participant_id: "p2",
      status: "selesai",
    });
    await waitFor(() => expect(cards()).toBe("2 0 1 0 0 1"));
    expect(screen.queryByText("43 menit")).toBeNull();
    expect(api.listParticipants).toHaveBeenCalledTimes(2);
    page.socket.stop();
  });

  it("kartu, kelas, dan pencarian menyaring; tabel berisi peserta yang sama", async () => {
    api.listParticipants.mockResolvedValue(sampleResponse([ANI, BUDI]));
    const page = setup();
    await waitFor(() => expect(names()).toHaveLength(2));
    const running = screen.getByRole("button", { name: /^Sedang Ujian/ });
    fireEvent.click(running);
    expect(running.getAttribute("aria-pressed")).toBe("true");
    expect(names()).toEqual(["Budi Santoso"]);
    // Angka kartu tidak ikut saringan status.
    expect(cards()).toBe("2 1 0 1 0 0");
    fireEvent.click(running);
    expect(names()).toHaveLength(2);

    fireEvent.change(screen.getByRole("searchbox"), { target: { value: "ANI" } });
    expect([names(), cards()]).toEqual([["Ani Lestari"], "1 1 0 0 0 0"]);
    fireEvent.click(running);
    expect(screen.getByText("Tidak ada peserta yang cocok dengan saringan.")).toBeTruthy();
    fireEvent.click(running);

    fireEvent.click(screen.getByRole("button", { name: "Tampilan tabel" }));
    const table = screen.getByRole("table", { name: "Live Monitoring" });
    expect(within(table).getAllByRole("row")).toHaveLength(2);
    expect(within(table).getByText("Ani Lestari")).toBeTruthy();
    page.socket.stop();
  });

  it("Jawaban hanya untuk peserta yang sudah mulai, dan fokus kembali setelah ditutup", async () => {
    api.listParticipants.mockResolvedValue(sampleResponse([ANI, BUDI]));
    api.getAnswers.mockResolvedValue({
      keys_visible: false,
      questions: [],
      passages: [],
      media: {},
    });
    const page = setup();
    await waitFor(() => expect(names()).toHaveLength(2));
    expect(screen.queryByRole("button", { name: "Jawaban Ani Lestari" })).toBeNull();
    const open = screen.getByRole("button", { name: "Jawaban Budi Santoso" });
    open.focus();
    fireEvent.click(open);
    const dialog = await screen.findByRole("dialog", { name: "Jawaban Budi Santoso" });
    await waitFor(() => expect(api.getAnswers).toHaveBeenCalledWith("e1", "p2"));
    fireEvent.click(within(dialog).getByRole("button", { name: "Tutup" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    await waitFor(() => expect(document.activeElement).toBe(open));
    page.socket.stop();
  });

  it("menu aksi mengikuti izin dan status, dan daftar dimuat ulang sesudah berhasil", async () => {
    useSession.getState().setPermissions(["participants:warn", "participants:extend_time"]);
    api.listParticipants.mockResolvedValue(sampleResponse([ANI, BUDI]));
    api.extendTime.mockResolvedValue(undefined);
    const page = setup();
    await waitFor(() => expect(names()).toHaveLength(2));
    // Ani belum pernah mulai, sehingga belum punya ID peserta.
    expect(screen.queryByRole("button", { name: "Aksi Ani Lestari" })).toBeNull();
    const menu = await openMenu("Budi Santoso");
    expect(
      within(menu)
        .getAllByRole("menuitem")
        .map((item) => item.textContent),
    ).toEqual(["Peringatkan", "Tambah Waktu"]);
    fireEvent.click(within(menu).getByRole("menuitem", { name: "Tambah Waktu" }));
    const dialog = await screen.findByRole("dialog", { name: "Tambah waktu Budi Santoso" });
    fireEvent.click(within(dialog).getByRole("button", { name: "+10" }));
    const loads = api.listParticipants.mock.calls.length;
    fireEvent.click(within(dialog).getByRole("button", { name: "Tambah Waktu" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(api.extendTime.mock.calls[0]?.slice(0, 3)).toEqual([
      "e1",
      "p2",
      { minutes: 10, reason: null },
    ]);
    expect(api.listParticipants).toHaveBeenCalledTimes(loads + 1);
    await waitFor(() =>
      expect(document.activeElement).toBe(
        screen.getByRole("button", { name: "Aksi Budi Santoso" }),
      ),
    );
    page.socket.stop();
  });

  it("tindakan massal mengikuti izin, kartu, dan peserta yang diblokir", async () => {
    const bulk = () =>
      screen
        .queryByRole("group", { name: "Tindakan untuk banyak siswa" })
        ?.textContent?.replace(/\)(?=\S)/g, ") ");
    const blocked = { ...BUDI, status: "diblokir", strikes: 5 };
    api.listParticipants.mockResolvedValue(sampleResponse([ANI, blocked]));
    api.unblockAll.mockResolvedValue({ processed: ["p2"], skipped: [] });
    const page = setup();
    await waitFor(() => expect(names()).toHaveLength(2));
    expect(bulk()).toBeUndefined();
    act(() =>
      useSession
        .getState()
        .setPermissions([
          "participants:extend_time",
          "participants:unblock",
          "participants:force_submit",
        ]),
    );
    expect(bulk()).toBe("Tambah Waktu SemuaBuka Semua Blokir (1)");
    await page.subscribe();

    fireEvent.click(screen.getByRole("button", { name: "Buka Semua Blokir (1)" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Buka semua blokir" });
    fireEvent.click(within(dialog).getByRole("checkbox", { name: /^Saya yakin/ }));
    fireEvent.click(within(dialog).getByRole("button", { name: "Buka Blokir" }));
    await screen.findByText("Blokir 1 siswa dibuka.");
    await page.emit("participant_status", {
      student_id: "s2",
      participant_id: "p2",
      status: "berlangsung",
    });
    fireEvent.click(screen.getAllByRole("button", { name: "Tutup" }).at(-1) as HTMLElement);
    // Tombolnya sudah tidak ada: fokus ke kartu yang sedang dipilih.
    await waitFor(() =>
      expect(document.activeElement).toBe(screen.getByRole("button", { name: /^Total Peserta/ })),
    );
    expect(bulk()).toBe("Tambah Waktu Semua");
    fireEvent.click(screen.getByRole("button", { name: /^Sedang Ujian/ }));
    expect(bulk()).toBe("Tambah Waktu SemuaPaksa Kumpul Massal");
    page.socket.stop();
  });

  it("pengawas sebagian ruang: tanpa Tambah Waktu Semua, event pengganti tidak memuat ulang", async () => {
    api.listParticipants.mockResolvedValue(
      sampleResponse([ANI, { ...BUDI, status: "diblokir" }], { whole_exam: false }),
    );
    const page = setup();
    act(() =>
      useSession.getState().setPermissions(["participants:extend_time", "participants:unblock"]),
    );
    await waitFor(() => expect(names()).toHaveLength(2));
    await page.subscribe();
    expect(screen.queryByRole("button", { name: "Tambah Waktu Semua" })).toBeNull();
    expect(screen.getByRole("button", { name: "Buka Semua Blokir (1)" })).toBeTruthy();
    const loads = api.listParticipants.mock.calls.length;
    await page.emit("withheld", {});
    await page.emit("violation", { student_id: "s2", strikes: 4 });
    expect(api.listParticipants).toHaveBeenCalledTimes(loads);
    page.socket.stop();
  });

  it("panel perangkat mengikuti device_event dan keputusan pengawas lain (PRC-09)", async () => {
    api.listParticipants.mockResolvedValue(sampleResponse([ANI]));
    api.listPendingDevices.mockResolvedValue([]);
    act(() => useSession.getState().setPermissions(["devices:decide"]));
    const page = setup();
    const heading = () => screen.queryByRole("heading", { name: /^Siswa Login di Perangkat Lain/ });
    await waitFor(() => expect(names()).toHaveLength(1));
    await page.subscribe();
    await waitFor(() => expect(api.listPendingDevices).toHaveBeenCalled());
    expect(heading()).toBeNull();

    api.listPendingDevices.mockResolvedValue([sampleRequest()]);
    await page.emit("device_event", { kind: "reset_requested", student_id: "s1", exam_id: "e1" });
    await waitFor(() => expect(heading()?.textContent).toContain("(1)"), { timeout: 3_000 });

    api.listPendingDevices.mockResolvedValue([]);
    await page.emit("device_event", { kind: "decided", exam_id: "e1" });
    await waitFor(() => expect(heading()).toBeNull(), { timeout: 3_000 });
    page.socket.stop();
  });

  it("50 peserta per halaman; halaman yang menjadi kosong kembali ke awal", async () => {
    const many = Array.from({ length: 51 }, (_, n) =>
      sampleParticipant({ student_id: `s${n}`, name: `Siswa ${n}`, status: "sudah_login" }),
    );
    api.listParticipants.mockResolvedValue(sampleResponse(many));
    const page = setup();
    await waitFor(() => expect(names()).toHaveLength(50));
    await page.subscribe();
    fireEvent.click(screen.getByRole("button", { name: /^Sudah Masuk/ }));
    fireEvent.click(screen.getByRole("button", { name: "Berikutnya" }));
    expect(names()).toEqual(["Siswa 50"]);
    await page.emit("participant_status", {
      student_id: "s50",
      participant_id: null,
      status: "terjadwal",
    });
    await waitFor(() => expect(names()).toHaveLength(50));
    page.socket.stop();
  });

  it("presence tidak diketahui diberitahukan; ujian tanpa peserta punya keterangan", async () => {
    api.listParticipants.mockResolvedValue(sampleResponse([], { presence_available: false }));
    const page = setup();
    expect(await screen.findByText(/^Status masuk siswa sedang tidak diketahui/)).toBeTruthy();
    expect(screen.getByText("Belum ada peserta di ujian ini.")).toBeTruthy();
    page.socket.stop();
  });

  it("gangguan sesaat mempertahankan daftar; akses yang dicabut menutupnya", async () => {
    api.listParticipants.mockResolvedValueOnce(sampleResponse([ANI, BUDI]));
    const page = setup();
    await waitFor(() => expect(names()).toHaveLength(2));
    api.listParticipants.mockRejectedValueOnce(new TypeError("jaringan"));
    await page.subscribe();
    await waitFor(() => expect(api.listParticipants).toHaveBeenCalledTimes(2));
    expect(names()).toHaveLength(2);

    api.listParticipants.mockRejectedValue(
      new ApiError(403, { code: "forbidden", message: "Akses ditolak.", details: {} } as never),
    );
    await act(async () => {
      await page.client
        .fetchQuery({
          queryKey: ["monitoring", "roster", "e1"],
          queryFn: () => api.listParticipants("e1") as Promise<never>,
          staleTime: 0,
        })
        .catch(() => undefined);
    });
    expect((await screen.findByRole("alert")).textContent).toBe("Akses ditolak.");
    expect(screen.queryByRole("list", { name: "Live Monitoring" })).toBeNull();
    page.socket.stop();
  });
});
