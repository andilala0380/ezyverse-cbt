import { describe, expect, it } from "vitest";

import { mediaTagsToMarkdown, parseMediaLabel, resolveMedia } from "./media";

const ID = "0193a000-0000-7000-8000-0000000000ab";

describe("parseMediaLabel", () => {
  it.each([
    ["Peta", { kind: "image", title: "Peta" }],
    ["Peta | 300 ", { kind: "image", title: "Peta", width: 300 }],
    ["Peta|300px", { kind: "image", title: "Peta", width: 300 }],
    ["Peta|0", { kind: "image", title: "Peta" }],
    ["Peta|-5", { kind: "image", title: "Peta" }],
    ["Peta|lebar", { kind: "image", title: "Peta" }],
    ["|250", { kind: "image", title: "", width: 250 }],
    ["Audio: Dialog 1", { kind: "audio", title: "Dialog 1" }],
    ["audio", { kind: "audio", title: "" }],
    ["AUDIO:", { kind: "audio", title: "" }],
    ["Audiovisual", { kind: "image", title: "Audiovisual" }],
    ["Audio dialog", { kind: "image", title: "Audio dialog" }],
    ["Video: Gunung meletus|480", { kind: "video", title: "Gunung meletus", width: 480 }],
    [undefined, { kind: "image", title: "" }],
  ])("%s", (alt, expected) => {
    expect(parseMediaLabel(alt)).toEqual(expected);
  });
});

describe("resolveMedia (BE §14, Q-147)", () => {
  const urls = { [ID]: "/api/v1/media/a?exp=1&sig=b" };

  it("memakai URL dari server, tanpa membedakan huruf besar", () => {
    expect(resolveMedia(`media:${ID}`, urls)).toBe(urls[ID]);
    expect(resolveMedia(`media:${ID.toUpperCase()}`, urls)).toBe(urls[ID]);
  });

  it.each([
    undefined,
    "",
    "media:",
    "media:constructor",
    "media:0193a000-0000-7000-8000-0000000000ff",
    "https://contoh.invalid/a.png",
    "//contoh.invalid/a.png",
    "/uploads/a.png",
    "data:image/png;base64,AAAA",
    ID,
  ])("%s tidak dimuat", (ref) => {
    expect(resolveMedia(ref, urls)).toBeNull();
  });
});

describe("mediaTagsToMarkdown (aturan v1.6)", () => {
  it("mengubah tag media beserta alt dan lebarnya", () => {
    expect(mediaTagsToMarkdown('a<audio controls src="media:1"></audio>b')).toBe(
      "a\n\n![Audio](media:1)\n\nb",
    );
    expect(mediaTagsToMarkdown("<video src='media:2' />")).toBe("\n\n![Video](media:2)\n\n");
    expect(mediaTagsToMarkdown('<img src="media:3" alt="Peta" width="200">')).toBe(
      "\n\n![Peta|200](media:3)\n\n",
    );
    expect(mediaTagsToMarkdown('<img style="width: 120px" src="media:4">')).toBe(
      "\n\n![|120](media:4)\n\n",
    );
  });

  it("teks biasa dan tag lain tidak berubah", () => {
    const text = "2 < 3, <b>tebal</b>, ![Peta|300](media:1), $a<b$";
    expect(mediaTagsToMarkdown(text)).toBe(text);
  });

  it("`$` di alamat tidak dibaca sebagai pola pengganti", () => {
    expect(mediaTagsToMarkdown('<audio src="media:$&$1">')).toBe("\n\n![Audio](media:$&$1)\n\n");
  });
});
