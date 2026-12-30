import "fake-indexeddb/auto";

import { fireEvent, screen, waitFor } from "@testing-library/react";
import Dexie from "dexie";
import { Route, Routes, useLocation } from "react-router";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { ApiError } from "@/shared/lib/api-client";
import { openLocalExam, pendingWarningAcks, queueWarningAck } from "@/shared/lib/offline";
import { RealtimeContext } from "@/shared/lib/realtime";
import { useSession } from "@/shared/lib/session";

import { openRealtime } from "../../../test/realtime";
import { renderWithProviders } from "../../../test/render";
import { signIn } from "../../../test/session";
import { studentExamKeys } from "../queries";

import { useHoldNotices, useProctorNotices } from "./context";
import { ProctorNotices } from "./ProctorNotices";

const mocks = vi.hoisted(() => ({ acknowledgeWarning: vi.fn(), playChime: vi.fn() }));
vi.mock("../api", () => ({ acknowledgeWarning: mocks.acknowledgeWarning }));
vi.mock("@/shared/lib/chime", () => ({ playChime: mocks.playChime }));

const warning = (id: string, message: string) => ({
  id,
  message,
  sent_at: "2026-12-30T01:05:00Z",
});
const event = (id: string, message: string) => ({ exam_id: "e1", ...warning(id, message) });

const STATE = "state";
const ZONE = "Asia/Jakarta";

/** Halaman uji: menampilkan alamat dan meneruskan teguran dari `/state`. */
function Page({ holding = false }: { holding?: boolean }) {
  const { receive } = useProctorNotices();
  useHoldNotices(holding);
  return (
    <>
      <p data-testid="path">{useLocation().pathname}</p>
      <button onClick={() => receive("e1", [warning("w1", "Tenang")])}>{STATE}</button>
    </>
  );
}

async function open(route = "/exam", holding = false) {
  const realtime = await openRealtime();
  const view = renderWithProviders(
    <RealtimeContext value={realtime.ws}>
      <ProctorNotices timeZone={ZONE}>
        <Routes>
          <Route path="*" element={<Page holding={holding} />} />
        </Routes>
      </ProctorNotices>
    </RealtimeContext>,
    { route },
  );
  return { ...realtime, ...view };
}

const path = () => screen.getByTestId("path").textContent;
const dialog = () => screen.queryByRole("alertdialog");
const acknowledge = () => fireEvent.click(screen.getByRole("button", { name: "Saya Mengerti" }));

beforeEach(() => {
  signIn("siswa-a");
  mocks.acknowledgeWarning.mockResolvedValue(undefined);
});
afterEach(async () => {
  vi.clearAllMocks();
  useSession.getState().clear();
  for (const name of await Dexie.getDatabaseNames()) await Dexie.delete(name);
});

describe("teguran pengawas (STU-11; ADR-0028)", () => {
  it("tampil dengan bunyi dan jam sekolah; Esc tidak menutupnya; Saya Mengerti mengirim konfirmasi", async () => {
    const { emit } = await open();
    await emit("proctor_warning", event("w1", "Fokus pada layar ujian Anda."));
    expect(dialog()?.textContent).toContain("Fokus pada layar ujian Anda.");
    expect(dialog()?.textContent).toContain("Dikirim pukul 08.05");
    expect(mocks.playChime).toHaveBeenCalledOnce();

    fireEvent.keyDown(dialog() as Element, { key: "Escape" });
    expect(dialog()).toBeTruthy();
    expect(mocks.acknowledgeWarning).not.toHaveBeenCalled();

    acknowledge();
    await waitFor(() => expect(mocks.acknowledgeWarning).toHaveBeenCalledWith("e1", "w1"));
    await waitFor(() => expect(dialog()).toBeNull());
  });

  it("fokus awal di dialog, bukan di tombolnya", async () => {
    const { emit } = await open();
    await emit("proctor_warning", event("w1", "Tenang"));
    await waitFor(() => expect(document.activeElement).toBe(dialog()));
  });

  it("satu per satu; teguran yang sama dari event dan state tampil sekali", async () => {
    const { emit } = await open();
    await emit("proctor_warning", event("w1", "Tenang"));
    await emit("proctor_warning", event("w2", "Jangan menoleh"));
    fireEvent.click(screen.getByText("state"));
    expect(dialog()?.textContent).toContain("Tenang");
    expect(dialog()?.textContent).toContain("1 peringatan lain menunggu");
    acknowledge();
    expect(await screen.findByText("Jangan menoleh")).toBeTruthy();
    acknowledge();
    await waitFor(() => expect(dialog()).toBeNull());
    fireEvent.click(screen.getByText("state"));
    expect(dialog()).toBeNull();
    expect(mocks.playChime).toHaveBeenCalledTimes(2);
  });

  it("ditahan selama jawaban dikumpulkan", async () => {
    const { emit } = await open("/exam", true);
    await emit("proctor_warning", event("w1", "Tenang"));
    expect(dialog()).toBeNull();
    expect(mocks.playChime).not.toHaveBeenCalled();
  });

  it("konfirmasi yang gagal terkirim tetap di perangkat, lalu dikirim saat halaman dibuka lagi", async () => {
    await openLocalExam("p1", "e1");
    mocks.acknowledgeWarning.mockRejectedValue(new TypeError("jaringan"));
    const first = await open();
    await first.emit("proctor_warning", event("w1", "Tenang"));
    acknowledge();
    await waitFor(() => expect(mocks.acknowledgeWarning).toHaveBeenCalled());
    expect(await pendingWarningAcks()).toEqual([{ id: "w1", examId: "e1" }]);
    first.unmount();
    first.ws.stop();

    mocks.acknowledgeWarning.mockReset().mockResolvedValue(undefined);
    await open();
    await waitFor(() => expect(mocks.acknowledgeWarning).toHaveBeenCalledWith("e1", "w1"));
    await waitFor(async () => expect(await pendingWarningAcks()).toEqual([]));
    fireEvent.click(screen.getByText("state"));
    expect(dialog()).toBeNull();
  });

  it("sesi berakhir: konfirmasi disimpan untuk siswa ini", async () => {
    await openLocalExam("p1", "e1");
    await queueWarningAck({ id: "w1", examId: "e1" });
    mocks.acknowledgeWarning.mockRejectedValue(
      new ApiError(401, { code: "session_revoked", message: "", details: {} } as never),
    );
    await open();
    await waitFor(() => expect(mocks.acknowledgeWarning).toHaveBeenCalledOnce());
    expect(await pendingWarningAcks()).toHaveLength(1);
  });

  it("ditolak untuk seterusnya: tidak diulang", async () => {
    await openLocalExam("p1", "e1");
    await queueWarningAck({ id: "w1", examId: "e1" });
    mocks.acknowledgeWarning.mockRejectedValue(
      new ApiError(404, { code: "not_found", message: "", details: {} } as never),
    );
    await open();
    await waitFor(async () => expect(await pendingWarningAcks()).toEqual([]));
    expect(mocks.acknowledgeWarning).toHaveBeenCalledOnce();
  });
});

describe("status dari pengawas (AC-05; Q-169 a)", () => {
  const collected = "Ujian dikumpulkan oleh pengawas";

  it("paksa kumpul → halaman hasil dengan penjelasan", async () => {
    const { emit } = await open("/exam/e1/kerjakan");
    await emit("force_submitted", { exam_id: "e1", reason: null });
    expect(path()).toBe("/exam/e1/hasil");
    expect(screen.getByRole("alertdialog", { name: collected })).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Tutup" }));
    await waitFor(() => expect(dialog()).toBeNull());
  });

  it("dikumpulkan sistem → dialog menyebut waktunya habis, bukan pengawas (Q-171)", async () => {
    const { emit } = await open("/exam/e1/kerjakan");
    await emit("force_submitted", { exam_id: "e1", reason: "time_over" });
    expect(path()).toBe("/exam/e1/hasil");
    const shown = screen.getByRole("alertdialog", { name: "Waktu ujian habis" });
    expect(shown.textContent).toContain("dikumpulkan otomatis oleh sistem");
    expect(shown.textContent).not.toContain("pengawas");
  });

  it("siswa yang mengerjakan ujian lain tidak dipindahkan", async () => {
    const { emit } = await open("/exam/e2/kerjakan");
    await emit("force_submitted", { exam_id: "e1", reason: null });
    expect(path()).toBe("/exam/e2/kerjakan");
    expect(screen.getByRole("alertdialog", { name: collected })).toBeTruthy();
    await emit("unblocked", { exam_id: "e3" });
    expect(screen.queryByText("Pengawas membuka blokir ujian Anda")).toBeNull();
  });

  it("blokir dibuka → Lanjutkan Ujian membuka halaman pengerjaan tanpa token", async () => {
    const { emit } = await open();
    await emit("unblocked", { exam_id: "e1" });
    expect(dialog()?.textContent).toContain("Pengawas membuka blokir ujian Anda");
    expect(mocks.playChime).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole("button", { name: "Lanjutkan Ujian" }));
    await waitFor(() => expect(path()).toBe("/exam/e1/kerjakan"));
    expect(dialog()).toBeNull();
  });

  it("status terbaru menggantikan pemberitahuan lama; Nanti menutupnya", async () => {
    const { emit } = await open();
    await emit("unblocked", { exam_id: "e1" });
    await emit("force_submitted", { exam_id: "e1", reason: null });
    expect(dialog()?.textContent).toContain(collected);
    await emit("reopened", { exam_id: "e1" });
    expect(dialog()?.textContent).toContain("Pengawas membuka kembali ujian Anda");
    fireEvent.click(screen.getByRole("button", { name: "Nanti" }));
    await waitFor(() => expect(dialog()).toBeNull());
    expect(path()).toBe("/exam/e1/hasil");
  });
});

it("daftar ujian ditandai usang oleh event dan setelah tersambung lagi (FE §10.3)", async () => {
  const realtime = await openRealtime();
  const { client } = renderWithProviders(
    <RealtimeContext value={realtime.ws}>
      <ProctorNotices>
        <Page />
      </ProctorNotices>
    </RealtimeContext>,
  );
  const stale = () => client.getQueryState(studentExamKeys.list)?.isInvalidated;
  const fresh = () => client.setQueryData(studentExamKeys.list, { items: [], server_now: "" });
  fresh();
  await realtime.emit("time_extension", { exam_id: "e1", minutes: 5, reason: "" });
  expect(stale()).toBe(true);
  fresh();
  expect(stale()).toBe(false);
  realtime.last().drop();
  await waitFor(() => expect(realtime.sockets).toHaveLength(2), { timeout: 3_000 });
  realtime.last().open();
  expect(stale()).toBe(true);
});
