import { describe, expect, it } from "vitest";

import { parseMediaLabel } from "@/shared/lib/markdown/media";

import {
  formulaMarkdown,
  insertText,
  listImages,
  mediaMarkdown,
  prefixLines,
  type Selected,
  withoutMedia,
  wrapSelection,
} from "./markdown-edits";

/** `|` menandai kursor; dua `|` menandai pilihan. */
function at(marked: string): Selected {
  const start = marked.indexOf("|");
  const last = marked.lastIndexOf("|");
  return { text: marked.replaceAll("|", ""), start, end: last === start ? start : last - 1 };
}
function show({ text, start, end }: Selected): string {
  return start === end
    ? `${text.slice(0, start)}|${text.slice(start)}`
    : `${text.slice(0, start)}|${text.slice(start, end)}|${text.slice(end)}`;
}

describe("toolbar editor (PRD QB-04)", () => {
  it("mengapit pilihan, dengan spasi tepi tetap di luar penanda", () => {
    expect(show(wrapSelection(at("satu |dua| tiga"), "**"))).toBe("satu **|dua|** tiga");
    expect(show(wrapSelection(at("satu| dua |tiga"), "**"))).toBe("satu **|dua|** tiga");
    expect(show(wrapSelection(at("satu |"), "*"))).toBe("satu *|*");
  });

  it("awalan baris berlaku untuk semua baris yang dipilih, juga dari tengah baris", () => {
    expect(prefixLines(at("a\nsa|tu\ndu|a\nb"), (i) => `${i + 1}. `).text).toBe(
      "a\n1. satu\n2. dua\nb",
    );
    expect(show(prefixLines(at("sa|tu"), () => "### "))).toBe("### sa|tu");
  });

  it("menyisipkan teks menggantikan pilihan", () => {
    expect(show(insertText(at("a |b| c"), "xyz"))).toBe("a xyz| c");
  });

  it("rumus sebaris dan di baris sendiri; tanda dolar dari pengguna tidak dobel", () => {
    expect(formulaMarkdown(" $x^2$ ", false)).toBe("$x^2$");
    expect(formulaMarkdown("x", true)).toBe("\n\n$$\nx\n$$\n\n");
  });
});

describe("media di teks", () => {
  it("gambar berlebar, audio, dan video dibaca kembali dengan jenis yang sama", () => {
    expect(mediaMarkdown("image", "a1", "Peta", 400)).toBe("![Peta|400](media:a1)");
    expect(mediaMarkdown("image", "a1", "Peta")).toBe("![Peta](media:a1)");
    expect(mediaMarkdown("audio", "a1", "dialog.mp3")).toBe("![Audio: dialog.mp3](media:a1)");
    expect(mediaMarkdown("video", "a1", "")).toBe("![Video](media:a1)");
  });

  it.each(["Video: rekaman", "audio", "a]b[c|d\ne"])("teks gambar %j tetap gambar", (title) => {
    const markdown = mediaMarkdown("image", "a1", title, 200);
    const alt = /^!\[([^\]]*)\]\(media:a1\)$/.exec(markdown)?.[1];
    expect(parseMediaLabel(alt)).toMatchObject({ kind: "image", width: 200 });
  });

  it("mendaftar gambar beserta letaknya, tanpa audio dan video", () => {
    const text = "a ![Peta|400](media:x1) ![Audio: b](media:x2) ![](media:x1)";
    const images = listImages(text);
    expect(images.map(({ id, title, width }) => [id, title, width])).toEqual([
      ["x1", "Peta", 400],
      ["x1", "", null],
    ]);
    expect(text.slice(images[0]?.start, images[0]?.end)).toBe("![Peta|400](media:x1)");
  });

  it("cuplikan daftar mengganti media dengan namanya", () => {
    const label = (kind: string) =>
      ({ image: "Gambar", audio: "Audio", video: "Video" })[kind] ?? "";
    expect(withoutMedia("![Gambar|400](media:a) lalu ![Audio: Dialog](media:b)", label)).toBe(
      "[Gambar] lalu [Audio: Dialog]",
    );
  });
});
