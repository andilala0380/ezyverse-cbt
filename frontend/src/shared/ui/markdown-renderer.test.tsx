import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { type ReactNode, useState } from "react";
import { I18nextProvider } from "react-i18next";
import { beforeAll, describe, expect, it, vi } from "vitest";

import { i18n } from "@/shared/i18n";
import fixtures from "@/shared/lib/markdown/fixtures/v16-render.json";
import { renderWithProviders } from "../../test/render";

import { MarkdownRenderer } from "./markdown-renderer";

const GAMBAR = "0193a000-0000-7000-8000-000000000001";
const SUARA = "0193a000-0000-7000-8000-000000000002";
const FILM = "0193a000-0000-7000-8000-000000000003";
const media = {
  [GAMBAR]: "/api/v1/media/gambar?exp=1&sig=a",
  [SUARA]: "/api/v1/media/suara?exp=1&sig=b",
  [FILM]: "/api/v1/media/film?exp=1&sig=c",
};

const I18n = ({ children }: { children: ReactNode }) => (
  <I18nextProvider i18n={i18n}>{children}</I18nextProvider>
);

/** Merender dan menunggu chunk renderer selesai dimuat. */
async function show(markdown: string) {
  const view = renderWithProviders(<MarkdownRenderer media={media}>{markdown}</MarkdownRenderer>);
  const root = view.container.querySelector<HTMLElement>('[data-slot="markdown"]');
  if (!root) throw new Error("tanpa wadah markdown");
  await waitFor(() => expect(root.querySelector('[data-slot="skeleton"]')).toBeNull());
  return { ...view, root };
}

// Impor pertama KaTeX di jsdom bisa lebih lama dari batas `waitFor`.
beforeAll(async () => {
  await import("@/shared/lib/markdown/markdown-content");
}, 30_000);

describe("MarkdownRenderer (FE §16, PRD QB-04, QB-05)", () => {
  it.each(fixtures)("sama dengan paket renderer v1.6: $markdown", async ({ markdown, html }) => {
    const { root } = await show(markdown);
    for (const visual of root.querySelectorAll(".katex-html")) visual.remove();
    // Tambahan v2 agar rumus blok yang panjang dapat digulir dengan keyboard.
    for (const block of root.querySelectorAll(".katex-display")) {
      expect(block.getAttribute("tabindex")).toBe("0");
      block.removeAttribute("tabindex");
    }
    expect(root.innerHTML).toBe(html);
  });

  it("gambar memakai URL server dengan lebar kustom", async () => {
    await show(`![Peta Jawa|300](media:${GAMBAR})`);
    const image = screen.getByRole("img", { name: "Peta Jawa" });
    expect(image.getAttribute("src")).toBe(media[GAMBAR]);
    expect(image.style.width).toBe("300px");
  });

  it("gambar tanpa lebar selebar wadah, dan tanpa teks alternatif tetap bernama", async () => {
    await show(`![](media:${GAMBAR})`);
    expect(screen.getByRole("img", { name: "Gambar" }).style.width).toBe("100%");
  });

  it("audio dan video tampil sebagai pemutar berjudul, juga dari tag HTML", async () => {
    const { root } = await show(
      `![Audio: Dialog 1](media:${SUARA})\n\n![Video: Letusan|480](media:${FILM})\n\n<audio src="media:${SUARA}"></audio>`,
    );
    const [first, fromTag] = root.querySelectorAll("audio");
    expect(first?.getAttribute("src")).toBe(media[SUARA]);
    expect(first?.getAttribute("aria-label")).toBe("Dialog 1");
    expect(first?.controls).toBe(true);
    expect(first?.autoplay).toBe(false);
    expect(fromTag?.getAttribute("aria-label")).toBe("Audio");
    const video = root.querySelector("video");
    expect(video?.getAttribute("src")).toBe(media[FILM]);
    expect(video?.parentElement?.style.width).toBe("480px");
  });

  it("alamat luar dan media di luar peta tidak dimuat", async () => {
    const { root } = await show(
      [
        "![Luar](https://contoh.invalid/a.png)",
        "![Audio: Luar](https://contoh.invalid/a.mp3)",
        '<video src="//contoh.invalid/a.mp4"></video>',
        "![Hilang](media:0193a000-0000-7000-8000-0000000000ff)",
      ].join("\n\n"),
    );
    expect(root.querySelector("[src]")).toBeNull();
    expect(screen.getAllByText("Gambar tidak tersedia")).toHaveLength(2);
    expect(screen.getByText("Audio tidak tersedia")).toBeTruthy();
    expect(screen.getByText("Video tidak tersedia")).toBeTruthy();
  });

  it("media yang gagal dimuat diganti keterangan tanpa alamatnya", async () => {
    const { root } = await show(`![Peta](media:${GAMBAR})`);
    fireEvent.error(screen.getByRole("img", { name: "Peta" }));
    expect(screen.getByText("Gambar tidak tersedia")).toBeTruthy();
    expect(screen.getByText("Peta")).toBeTruthy();
    expect(root.innerHTML).not.toContain("sig=");
  });

  it("pemutar gagal: dicoba lagi lewat tombol atau saat koneksi pulih", async () => {
    const { root } = await show(`![Audio: Dialog](media:${SUARA})`);
    const fail = () => {
      const player = root.querySelector("audio");
      if (!player) throw new Error("tanpa pemutar");
      fireEvent.error(player);
      expect(root.querySelector("audio")).toBeNull();
    };
    fail();
    fireEvent.click(screen.getByRole("button", { name: "Coba lagi" }));
    fail();
    fireEvent(window, new Event("online"));
    expect(root.querySelector("audio")?.getAttribute("src")).toBe(media[SUARA]);
  });

  it("salinan di perangkat: mengganti gambar yang gagal, bukan yang sudah tampil", async () => {
    const view = (url: string) => (
      <MarkdownRenderer media={{ [GAMBAR]: url }}>{`![Peta](media:${GAMBAR})`}</MarkdownRenderer>
    );
    const { rerender } = render(view("/server"), { wrapper: I18n });
    const image = await screen.findByRole("img", { name: "Peta" });
    fireEvent.error(image);
    expect(screen.queryByRole("img")).toBeNull();
    rerender(view("blob:1"));
    fireEvent.load(screen.getByRole("img"));
    rerender(view("blob:2"));
    expect(screen.getByRole("img").getAttribute("src")).toBe("blob:1");
  });

  it("ganti media mengganti elemen pemutar dan menghapus status gagal (STU-09)", async () => {
    const other = "0193a000-0000-7000-8000-000000000004";
    const urls = { ...media, [other]: "/api/v1/media/lain?exp=1&sig=d" };
    function Switcher() {
      const [id, setId] = useState(SUARA);
      return (
        <>
          <button type="button" onClick={() => setId(id === SUARA ? other : SUARA)}>
            ganti
          </button>
          <MarkdownRenderer media={urls}>{`![Audio: Dialog](media:${id})`}</MarkdownRenderer>
        </>
      );
    }
    const { container } = renderWithProviders(<Switcher />);
    const next = () => fireEvent.click(screen.getByRole("button", { name: "ganti" }));
    await waitFor(() => expect(container.querySelector("audio")).not.toBeNull());
    const first = container.querySelector("audio");
    next();
    const second = container.querySelector("audio");
    expect(second?.getAttribute("src")).toBe(urls[other]);
    expect(second).not.toBe(first);

    if (second) fireEvent.error(second);
    expect(screen.getByText("Audio tidak tersedia")).toBeTruthy();
    next();
    expect(container.querySelector("audio")?.getAttribute("src")).toBe(urls[SUARA]);
  });

  it("tautan dibuka di tab baru; alamat skrip menjadi teks", async () => {
    await show("[aman](https://contoh.invalid) dan [skrip](javascript:alert(1))");
    const link = screen.getByRole("link", { name: "aman" });
    expect(link.getAttribute("target")).toBe("_blank");
    expect(link.getAttribute("rel")).toBe("noopener noreferrer");
    expect(screen.queryByRole("link", { name: "skrip" })).toBeNull();
    expect(screen.getByText(/skrip/)).toBeTruthy();
  });

  it("perintah KaTeX tidak dapat membuat tautan, gambar, atau HTML", async () => {
    const { root } = await show(
      "$\\href{https://contoh.invalid}{x} \\includegraphics{https://contoh.invalid/a.png} \\htmlStyle{color:red}{y}$",
    );
    expect(root.querySelector("a, img, [href], [src]")).toBeNull();
  });

  it("chunk gagal dimuat: teks asli tetap terbaca", async () => {
    vi.resetModules();
    vi.doMock("@/shared/lib/markdown/markdown-content", () => {
      throw new Error("chunk gagal");
    });
    const quiet = vi.spyOn(console, "error").mockImplementation(() => undefined);
    const { MarkdownRenderer: Fresh } = await import("./markdown-renderer");
    renderWithProviders(<Fresh>{"Soal **nomor** satu"}</Fresh>);
    expect(await screen.findByText("Soal **nomor** satu")).toBeTruthy();
    expect(screen.getByText(/Format soal gagal dimuat/)).toBeTruthy();
    quiet.mockRestore();
    vi.doUnmock("@/shared/lib/markdown/markdown-content");
  });
});
