import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { useState } from "react";
import { I18nextProvider } from "react-i18next";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { i18n } from "@/shared/i18n";
import { ApiError } from "@/shared/lib/api-client";
import { TooltipProvider } from "@/shared/ui/tooltip-provider";

import { MarkdownEditor } from "./MarkdownEditor";
import { useMediaUploads } from "./use-media-uploads";

const api = vi.hoisted(() => ({ uploadMedia: vi.fn() }));
vi.mock("../api", () => api);

const LABEL = "Soal";

function Harness({ initial }: { initial: string }) {
  const [value, setValue] = useState(initial);
  const uploads = useMediaUploads({});
  return (
    <>
      <MarkdownEditor id="soal" label={LABEL} value={value} onChange={setValue} uploads={uploads} />
      <output data-testid="busy">{String(uploads.busy)}</output>
    </>
  );
}

function setup(initial = "") {
  render(
    <I18nextProvider i18n={i18n}>
      <TooltipProvider>
        <Harness initial={initial} />
      </TooltipProvider>
    </I18nextProvider>,
  );
  return screen.getByRole<HTMLTextAreaElement>("textbox", { name: "Soal" });
}

const png = (name = "image.png") => new File(["x"], name, { type: "image/png" });
const paste = (area: HTMLElement, files: File[], text = "") =>
  fireEvent.paste(area, { clipboardData: { files, getData: () => text } });
const media = (id: string, kind = "image") => ({ id, kind, url: `https://m.test/${id}` });

/** Janji yang diselesaikan dari luar. */
function deferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (reason: unknown) => void;
  const promise = new Promise<T>((yes, no) => {
    resolve = yes;
    reject = no;
  });
  return { promise, resolve, reject };
}

beforeEach(() => vi.resetAllMocks());

describe("gambar tempelan (PRD QB-04)", () => {
  it("langsung diunggah; teks yang diketik selama menunggu tidak hilang", async () => {
    const upload = deferred<unknown>();
    api.uploadMedia.mockReturnValue(upload.promise);
    const area = setup("Lihat ");
    area.setSelectionRange(6, 6);
    paste(area, [png()]);
    expect(area.value).toContain("[Mengunggah image.png #1]");
    expect(screen.getByTestId("busy").textContent).toBe("true");

    fireEvent.change(area, { target: { value: `${area.value} lalu jawab` } });
    upload.resolve(media("m1"));
    await waitFor(() => expect(area.value).toBe("Lihat ![Gambar|400](media:m1) lalu jawab"));
    expect(screen.getByTestId("busy").textContent).toBe("false");
  });

  it("dua gambar sekaligus masuk ke tempatnya masing-masing walau selesai terbalik", async () => {
    const first = deferred<unknown>();
    const second = deferred<unknown>();
    api.uploadMedia.mockReturnValueOnce(first.promise).mockReturnValueOnce(second.promise);
    const area = setup();
    paste(area, [png(), png()]);
    second.resolve(media("m2"));
    first.resolve(media("m1"));
    await waitFor(() => expect(area.value).toBe("![Gambar|400](media:m1)![Gambar|400](media:m2)"));
  });

  it("unggahan gagal: penandanya hilang dan alasannya tampil", async () => {
    api.uploadMedia.mockRejectedValue(
      new ApiError(422, {
        code: "validation_failed",
        message: "x",
        details: { fields: [{ field: "file", code: "type_not_allowed" }] },
      }),
    );
    const area = setup("Awal");
    paste(area, [png("a.svg")]);
    expect((await screen.findByRole("alert")).textContent).toContain(
      "a.svg gagal diunggah. Jenis berkas tidak didukung.",
    );
    expect(area.value).toBe("Awal");
  });

  it("salinan Word yang membawa teks ditempel sebagai teks, bukan gambar", () => {
    paste(setup(), [png()], "teks dari Word");
    expect(api.uploadMedia).not.toHaveBeenCalled();
  });
});

describe("toolbar", () => {
  it("satu perhentian Tab dengan nama, dan menebalkan pilihan", () => {
    const area = setup("satu dua");
    const toolbar = screen.getByRole("toolbar", { name: "Format untuk Soal" });
    const buttons = within(toolbar).getAllByRole("button");
    expect(buttons.filter((button) => button.tabIndex === 0)).toHaveLength(1);
    area.setSelectionRange(5, 8);
    fireEvent.click(within(toolbar).getByRole("button", { name: "Tebal" }));
    expect(area.value).toBe("satu **dua**");
    expect([area.selectionStart, area.selectionEnd]).toEqual([7, 10]);
  });

  it("rumus dari templat disisipkan di posisi kursor", async () => {
    const area = setup("Hitung .");
    area.setSelectionRange(7, 7);
    fireEvent.click(screen.getByRole("button", { name: "Sisipkan rumus" }));
    const dialog = await screen.findByRole("dialog", { name: "Rumus matematika" });
    fireEvent.click(within(dialog).getByRole("button", { name: "Akar" }));
    fireEvent.click(within(dialog).getByRole("button", { name: "Sisipkan" }));
    expect(area.value).toBe("Hitung $\\sqrt{x}$.");
  });

  it("lebar gambar diubah dan ditolak di luar 50–1200", async () => {
    const area = setup("![Peta|400](media:m1) dan ![Peta|400](media:m1)");
    fireEvent.click(screen.getByRole("button", { name: "Gambar 2 · 400 px" }));
    const dialog = await screen.findByRole("dialog", { name: "Atur gambar" });
    const width = within(dialog).getByRole("textbox", { name: "Lebar (piksel)" });
    fireEvent.change(width, { target: { value: "20" } });
    fireEvent.click(within(dialog).getByRole("button", { name: "Terapkan" }));
    expect(within(dialog).getByRole("alert").textContent).toContain("50 sampai 1200");
    fireEvent.click(within(dialog).getByRole("button", { name: "Penuh" }));
    fireEvent.click(within(dialog).getByRole("button", { name: "Terapkan" }));
    expect(area.value).toBe("![Peta|400](media:m1) dan ![Peta](media:m1)");
  });
});
