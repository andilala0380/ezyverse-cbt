import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { I18nextProvider } from "react-i18next";
import { afterEach, describe, expect, it, vi } from "vitest";

import { i18n } from "@/shared/i18n";
import { ApiError, type ErrorCode } from "@/shared/lib/api-client";
import { Toaster } from "@/shared/ui/toast";

import type { Action } from "../actions";
import { sampleParticipant } from "../test-utils";
import ActionDialog, { ExtendAllDialog } from "./ActionDialog";

const api = vi.hoisted(() => ({
  warn: vi.fn(),
  extendTime: vi.fn(),
  reopen: vi.fn(),
  unblock: vi.fn(),
  forceSubmit: vi.fn(),
  kick: vi.fn(),
}));
vi.mock("../api", () => api);

const TARGET = { exam: "e1", id: "p2", name: "Budi" };
const PRESETS = ["Fokus pada layar ujian Anda.", "Simpan ponsel Anda."];

function open(action: Action) {
  const onClose = vi.fn();
  const onChanged = vi.fn();
  render(
    <QueryClientProvider client={new QueryClient()}>
      <I18nextProvider i18n={i18n}>
        <Toaster>
          <ActionDialog
            action={action}
            target={TARGET}
            presets={PRESETS}
            onClose={onClose}
            onChanged={onChanged}
          />
        </Toaster>
      </I18nextProvider>
    </QueryClientProvider>,
  );
  return { onClose, onChanged };
}

const refused = (status: number, code: ErrorCode, details: Record<string, unknown> = {}) =>
  new ApiError(status, { code, message: "Pesan server.", details } as never);
const press = (name: string) => fireEvent.click(screen.getByRole("button", { name }));
const type = (label: string, value: string) =>
  fireEvent.change(screen.getByLabelText(label), { target: { value } });
const alertText = async () => (await screen.findByRole("alert")).textContent;

afterEach(() => vi.resetAllMocks());

describe("ActionDialog (PRD PRC-03..08)", () => {
  it("Peringatkan: preset mengisi pesan yang masih bisa diubah; daftar tidak dimuat ulang", async () => {
    api.warn.mockResolvedValue(undefined);
    const { onClose, onChanged } = open("warn");
    press("Kirim");
    expect(await alertText()).toBe("Wajib diisi.");
    press("Simpan ponsel Anda.");
    expect(screen.getByRole("button", { name: "Simpan ponsel Anda." }).ariaPressed).toBe("true");
    type("Pesan", "  Simpan ponsel Anda sekarang. ");
    press("Kirim");
    await waitFor(() => expect(onClose).toHaveBeenCalledOnce());
    expect(api.warn).toHaveBeenCalledExactlyOnceWith("e1", "p2", "Simpan ponsel Anda sekarang.");
    expect(onChanged).not.toHaveBeenCalled();
    expect(await screen.findByText("Peringatan dikirim ke Budi.")).toBeTruthy();
  });

  it("Tambah Waktu: kiriman ulang memakai kunci yang sama selama isinya sama", async () => {
    api.extendTime
      .mockRejectedValueOnce(new TypeError("jaringan"))
      .mockRejectedValueOnce(
        refused(422, "validation_failed", {
          fields: [{ field: "reason", code: "invalid" }],
        }),
      )
      .mockResolvedValue(undefined);
    const { onClose, onChanged } = open("extend_time");
    press("+15");
    type("Alasan (opsional)", "Listrik padam");
    press("Tambah Waktu");
    await alertText();
    press("Tambah Waktu");
    expect(await screen.findByText("Isian tidak valid.")).toBeTruthy();
    type("Alasan (opsional)", "Listrik mati");
    press("Tambah Waktu");
    await waitFor(() => expect(onClose).toHaveBeenCalledOnce());
    expect(onChanged).toHaveBeenCalledOnce();
    const [first, second, third] = api.extendTime.mock.calls;
    expect(first?.slice(0, 3)).toEqual(["e1", "p2", { minutes: 15, reason: "Listrik padam" }]);
    expect(second?.[3]).toBe(first?.[3]);
    expect(third?.[3]).not.toBe(first?.[3]);
  });

  it("Buka Kembali: menit yang dibutuhkan disebut dan diisikan", async () => {
    api.reopen
      .mockRejectedValueOnce(refused(409, "no_time_left", { needed_minutes: 12 }))
      .mockResolvedValue(undefined);
    const { onClose } = open("reopen");
    press("Buka Kembali");
    expect(await alertText()).toContain("minimal 12 menit");
    expect(screen.getByLabelText<HTMLInputElement>("Tambahan (menit)").value).toBe("12");
    press("Buka Kembali");
    await waitFor(() => expect(onClose).toHaveBeenCalledOnce());
    expect(api.reopen.mock.calls).toEqual([
      ["e1", "p2", 0],
      ["e1", "p2", 12],
    ]);
  });

  it("Buka Kembali: kebutuhan di atas 120 menit tidak dapat dikirim", async () => {
    api.reopen.mockRejectedValue(refused(409, "no_time_left", { needed_minutes: 300 }));
    open("reopen");
    press("Buka Kembali");
    expect(await alertText()).toContain("300 menit");
    expect(screen.getByRole<HTMLButtonElement>("button", { name: "Buka Kembali" }).disabled).toBe(
      true,
    );
  });

  it.each([
    ["unblock", "unblock", "Buka Blokir"],
    ["force_submit", "forceSubmit", "Paksa Kumpul"],
    ["kick", "kick", "Keluarkan"],
  ] as const)(
    "%s meminta konfirmasi dan menyebut status yang sudah berubah",
    async (action, call, label) => {
      api[call]
        .mockRejectedValueOnce(refused(409, "invalid_transition", { status: "selesai" }))
        .mockResolvedValue(undefined);
      const { onClose, onChanged } = open(action);
      expect(screen.getByRole("alertdialog").textContent).toContain("Budi");
      expect(api[call]).not.toHaveBeenCalled();
      press(label);
      expect(await alertText()).toBe("Tidak dapat dilakukan karena status siswa sekarang Selesai.");
      expect(onChanged).not.toHaveBeenCalled();
      press(label);
      await waitFor(() => expect(onClose).toHaveBeenCalledOnce());
      expect(api[call]).toHaveBeenLastCalledWith("e1", "p2");
      expect(onChanged).toHaveBeenCalledOnce();
    },
  );
});

const FINISHED = [sampleParticipant({ participant_id: "p1", status: "selesai" })];

describe("ExtendAllDialog (PRD PRC-04)", () => {
  function openAll() {
    const onClose = vi.fn();
    const onChanged = vi.fn();
    render(
      <QueryClientProvider client={new QueryClient()}>
        <I18nextProvider i18n={i18n}>
          <Toaster>
            <ExtendAllDialog
              exam={TARGET.exam}
              participants={FINISHED}
              onClose={onClose}
              onChanged={onChanged}
            />
          </Toaster>
        </I18nextProvider>
      </QueryClientProvider>,
    );
    press("+10");
    return { onClose, onChanged };
  }

  it("menambah waktu semua siswa di sesi yang berjalan", async () => {
    api.extendTime
      .mockRejectedValueOnce(refused(409, "exam_not_open"))
      .mockResolvedValue({ processed: ["p2"], skipped: [] });
    const { onClose, onChanged } = openAll();
    press("Tambah Waktu");
    expect(await alertText()).toBe("Pesan server.");
    expect(onChanged).not.toHaveBeenCalled();
    press("Tambah Waktu");
    await waitFor(() => expect(onClose).toHaveBeenCalledOnce());
    expect(onChanged).toHaveBeenCalledOnce();
    expect(api.extendTime.mock.calls[1]?.slice(0, 3)).toEqual([
      "e1",
      null,
      { minutes: 10, reason: null },
    ]);
    expect(
      await screen.findByText("Waktu semua siswa di sesi yang berjalan ditambah 10 menit."),
    ).toBeTruthy();
  });

  it("siswa yang sudah selesai disebut namanya", async () => {
    api.extendTime.mockResolvedValue({
      processed: [],
      skipped: [{ id: "p1", reason: "finished" }],
    });
    const { onClose, onChanged } = openAll();
    press("Tambah Waktu");
    const skipped = await screen.findByRole("list", { name: "Data yang dilewati" });
    expect(skipped.textContent).toBe("Ani LestariSudah selesai.");
    expect(onChanged).toHaveBeenCalledOnce();
    // *Tutup* juga ada di pojok dialog.
    fireEvent.click(screen.getAllByRole("button", { name: "Tutup" }).at(-1) as HTMLElement);
    expect(onClose).toHaveBeenCalledOnce();
  });
});
