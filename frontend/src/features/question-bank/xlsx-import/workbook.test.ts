import JSZip from "jszip";
import { describe, expect, it } from "vitest";

import { readFirstSheet, WorkbookError } from "./workbook";

const MAIN = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
const REL = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const PKG = "http://schemas.openxmlformats.org/package/2006/relationships";

interface Book {
  sheets: { id: string; target: string }[];
  parts: Record<string, string>;
  shared?: string;
}

async function workbook({ sheets, parts, shared }: Book): Promise<Uint8Array> {
  const zip = new JSZip();
  zip.file(
    "xl/workbook.xml",
    `<workbook xmlns="${MAIN}" xmlns:r="${REL}"><sheets>${sheets
      .map((sheet, index) => `<sheet name="L${index}" sheetId="${index + 1}" r:id="${sheet.id}"/>`)
      .join("")}</sheets></workbook>`,
  );
  zip.file(
    "xl/_rels/workbook.xml.rels",
    `<Relationships xmlns="${PKG}">${sheets
      .map(
        (sheet) =>
          `<Relationship Id="${sheet.id}" Type="${REL}/worksheet" Target="${sheet.target}"/>`,
      )
      .join("")}</Relationships>`,
  );
  if (shared) zip.file("xl/sharedStrings.xml", `<sst xmlns="${MAIN}">${shared}</sst>`);
  for (const [path, body] of Object.entries(parts)) zip.file(path, body);
  return zip.generateAsync({ type: "uint8array" });
}

const sheet = (rows: string, prefix = "") =>
  prefix
    ? `<${prefix}:worksheet xmlns:${prefix}="${MAIN}"><${prefix}:sheetData>${rows}</${prefix}:sheetData></${prefix}:worksheet>`
    : `<worksheet xmlns="${MAIN}"><sheetData>${rows}</sheetData></worksheet>`;

describe("readFirstSheet", () => {
  it("membaca shared string, inline string, angka, dan sel yang dilompati", async () => {
    const data = await workbook({
      sheets: [{ id: "rId1", target: "worksheets/sheet1.xml" }],
      shared:
        "<si><t>tipe</t></si><si><r><t>Ibu </t></r><r><t>kota</t></r><rPh><t>abaikan</t></rPh></si>",
      parts: {
        "xl/worksheets/sheet1.xml": sheet(
          `<row r="1"><c r="A1" t="s"><v>0</v></c><c r="C1" t="inlineStr"><is><t> soal </t></is></c></row>` +
            `<row r="2"><c r="A2"><v>  </v></c></row>` +
            `<row r="4"><c r="B4" t="s"><v>1</v></c><c r="D4"><v>1.5</v></c><c r="E4" t="e"><v>#DIV/0!</v></c><c r="F4" t="str"><v>hasil</v></c></row>`,
        ),
      },
    });
    expect(await readFirstSheet(data)).toEqual([
      { row: 1, cells: ["tipe", "", " soal "] },
      { row: 4, cells: ["", "Ibu kota", "", "1.5", "", "hasil"] },
    ]);
  });

  it("memakai lembar pertama menurut urutan workbook, target absolut, dan prefiks namespace", async () => {
    const data = await workbook({
      sheets: [
        { id: "rId7", target: "/xl/worksheets/kedua.xml" },
        { id: "rId1", target: "worksheets/sheet1.xml" },
      ],
      parts: {
        "xl/worksheets/sheet1.xml": sheet(
          `<row r="1"><c r="A1" t="inlineStr"><is><t>bukan</t></is></c></row>`,
        ),
        "xl/worksheets/kedua.xml": sheet(
          `<x:row><x:c t="inlineStr"><x:is><x:t>pertama</x:t></x:is></x:c><x:c><x:v>2</x:v></x:c></x:row>`,
          "x",
        ),
      },
    });
    expect(await readFirstSheet(data)).toEqual([{ row: 1, cells: ["pertama", "2"] }]);
  });

  it("menolak berkas yang bukan .xlsx atau tanpa lembar", async () => {
    const code = (promise: Promise<unknown>) =>
      promise.then(
        () => null,
        (error: unknown) => (error instanceof WorkbookError ? error.code : String(error)),
      );
    expect(await code(readFirstSheet(new TextEncoder().encode("bukan zip")))).toBe("not_xlsx");
    const empty = new JSZip();
    empty.file("word/document.xml", "<w/>");
    expect(await code(readFirstSheet(await empty.generateAsync({ type: "uint8array" })))).toBe(
      "not_xlsx",
    );
    expect(await code(readFirstSheet(await workbook({ sheets: [], parts: {} })))).toBe("no_sheet");
    const broken = await workbook({
      sheets: [{ id: "rId1", target: "worksheets/sheet1.xml" }],
      parts: { "xl/worksheets/sheet1.xml": "<worksheet" },
    });
    expect(await code(readFirstSheet(broken))).toBe("not_xlsx");
  });
});
