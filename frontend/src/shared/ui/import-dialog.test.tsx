import { fireEvent, screen, waitFor, within } from "@testing-library/react";
import { useState } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { ApiError } from "@/shared/lib/api-client";
import { multipart, useImportJob, type Job, type Upload } from "@/shared/lib/import-job";

import { renderWithProviders } from "../../test/render";

import { ImportDialog, type ImportSpec } from "./import-dialog";

const api = vi.hoisted(() => ({ GET: vi.fn() }));
vi.mock("@/shared/lib/api-client", async (original) => ({
  ...(await original<typeof import("@/shared/lib/api-client")>()),
  api,
}));

const SPEC: ImportSpec = {
  title: "Import siswa",
  description: "Keterangan",
  accept: ".xlsx",
  maxBytes: 10,
  columns: [{ name: "username", required: true, hint: "Huruf dan angka." }],
  fieldHeader: "Kolom",
};

const job = (over: Partial<Job>): Job => ({
  status: "running",
  kind: "import_students",
  total: 3,
  processed: 1,
  created: 0,
  updated: 0,
  failed: 0,
  errors: [],
  ...over,
});

const send = vi.fn<(upload: Upload) => Promise<string>>();

function Page() {
  const [open, setOpen] = useState(true);
  const importer = useImportJob(send, ["students"]);
  return (
    <>
      <button onClick={() => setOpen(true)}>{"Buka"}</button>
      {open ? (
        <ImportDialog spec={SPEC} importer={importer} onClose={() => setOpen(false)} />
      ) : null}
    </>
  );
}

const pick = (content: string) =>
  fireEvent.change(screen.getByLabelText("Berkas"), {
    target: { files: [new File([content], "siswa.xlsx")] },
  });
const submit = () => fireEvent.click(screen.getByRole("button", { name: "Import" }));

beforeEach(() => vi.useFakeTimers({ shouldAdvanceTime: true }));
afterEach(() => {
  vi.useRealTimers();
  vi.resetAllMocks();
});

describe("ImportDialog (MST-02, MST-03, MST-08, Q-144)", () => {
  it("berkas wajib dan ukurannya diperiksa sebelum diunggah", () => {
    renderWithProviders(<Page />);
    submit();
    expect(screen.getByText("Wajib diisi.")).toBeTruthy();
    pick("lebih dari sepuluh");
    submit();
    expect(screen.getByText("Berkas terlalu besar atau isinya terlalu banyak.")).toBeTruthy();
    expect(send).not.toHaveBeenCalled();
  });

  it("mengirim ulang berkas yang sama memakai kunci yang sama; berkas baru kunci baru", async () => {
    send.mockRejectedValue(new TypeError("koneksi putus"));
    renderWithProviders(<Page />);
    pick("a");
    submit();
    expect(await screen.findByRole("alert")).toBeTruthy();
    submit();
    await waitFor(() => expect(send).toHaveBeenCalledTimes(2));
    await screen.findByRole("alert");
    send.mockRejectedValue(
      new ApiError(422, {
        code: "validation_failed",
        message: "Data tidak valid.",
        details: { fields: [{ field: "file", code: "type_not_allowed" }] },
      }),
    );
    pick("b");
    submit();
    expect(await screen.findByText("Jenis berkas tidak didukung.")).toBeTruthy();
    const keys = send.mock.calls.map(([upload]) => upload.key);
    expect(keys[0]).toMatch(/^[0-9a-f-]{36}$/);
    expect(keys[1]).toBe(keys[0]);
    expect(keys[2]).not.toBe(keys[0]);
  });

  it("job dibaca tiap 2 detik, tetap dipantau saat dialog ditutup, lalu hasilnya tampil", async () => {
    send.mockResolvedValue("j1");
    api.GET.mockResolvedValue({ data: job({}) });
    const { client } = renderWithProviders(<Page />);
    const refreshed = vi.spyOn(client, "invalidateQueries");
    pick("a");
    submit();
    expect(await screen.findByText("Memproses 1 dari 3…")).toBeTruthy();
    fireEvent.keyDown(screen.getByRole("dialog"), { key: "Escape" });
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());

    api.GET.mockResolvedValue({
      data: job({
        status: "succeeded",
        processed: 3,
        created: 1,
        failed: 2,
        errors: [
          { row: 3, field: "kelas", code: "invalid" },
          {
            row: 4,
            field: "username",
            code: "constraint_violation",
            constraint: "ssd_student_staff",
          },
        ],
      }),
    });
    await vi.advanceTimersByTimeAsync(2_100);
    await waitFor(() => expect(refreshed).toHaveBeenCalledWith({ queryKey: ["students"] }));
    const calls = api.GET.mock.calls.length;
    await vi.advanceTimersByTimeAsync(6_000);
    expect(api.GET.mock.calls.length).toBe(calls);

    fireEvent.click(screen.getByRole("button", { name: "Buka" }));
    const table = await screen.findByRole("table", { name: "Baris yang gagal" });
    expect(
      within(table)
        .getAllByRole("row")
        .slice(1)
        .map((row) => row.textContent),
    ).toEqual([
      "3kelasIsian tidak valid atau tidak ada di data master.",
      "4usernameAkun siswa ini juga memegang peran staf.",
    ]);
    fireEvent.click(screen.getByRole("button", { name: "Import berkas lain" }));
    expect(screen.getByLabelText("Berkas")).toBeTruthy();
  });

  it("multipart menaruh berkas di field file dan kunci di header", () => {
    const file = new File(["isi"], "siswa.xlsx");
    const init = multipart({ file, key: "kunci" });
    expect(init.params.header["Idempotency-Key"]).toBe("kunci");
    expect((init.bodySerializer().get("file") as File).name).toBe("siswa.xlsx");
  });
});
