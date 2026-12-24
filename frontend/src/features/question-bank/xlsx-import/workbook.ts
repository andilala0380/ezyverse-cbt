// Pembaca .xlsx minimal (Q-137 opsi a; FE §2): berkas dibuka dengan JSZip, XML-nya dibaca dengan
// DOMParser, tanpa pustaka Excel. Hanya teks sel lembar pertama yang dibaca (shared string, inline
// string, angka, hasil rumus teks); format sel, gambar, dan rumus diabaikan.
import JSZip from "jszip";

const MAIN_NS = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
const DOC_REL_NS = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const PKG_REL_NS = "http://schemas.openxmlformats.org/package/2006/relationships";

/** `not_xlsx`: bukan ZIP atau bukan workbook; `no_sheet`: workbook tanpa lembar. */
export type WorkbookErrorCode = "not_xlsx" | "no_sheet";

export class WorkbookError extends Error {
  readonly code: WorkbookErrorCode;

  constructor(code: WorkbookErrorCode) {
    super(code);
    this.name = "WorkbookError";
    this.code = code;
  }
}

/** Baris lembar yang punya sel: `row` = nomor baris Excel (mulai 1), `cells[0]` = kolom A. */
export interface SheetRow {
  row: number;
  cells: string[];
}

export type WorkbookInput = ArrayBuffer | Uint8Array | Blob;

function xml(text: string): Document {
  const doc = new DOMParser().parseFromString(text, "application/xml");
  if (doc.getElementsByTagName("parsererror").length > 0) {
    throw new WorkbookError("not_xlsx");
  }
  return doc;
}

async function part(zip: JSZip, path: string): Promise<Document | null> {
  const file = zip.file(path);
  return file ? xml(await file.async("string")) : null;
}

function children(parent: Element, name: string): Element[] {
  return Array.from(parent.children).filter(
    (child) => child.namespaceURI === MAIN_NS && child.localName === name,
  );
}

/** Teks `<si>` / `<is>`: `<t>` langsung atau gabungan `<r><t>` (teks fonetik `<rPh>` diabaikan). */
function richText(item: Element): string {
  const plain = children(item, "t")[0];
  if (plain) return plain.textContent ?? "";
  return children(item, "r")
    .map((run) => children(run, "t")[0]?.textContent ?? "")
    .join("");
}

/** Path bagian lembar pertama menurut urutan `<sheets>` di `xl/workbook.xml`. */
async function firstSheetPath(zip: JSZip): Promise<string> {
  const workbook = await part(zip, "xl/workbook.xml");
  const rels = await part(zip, "xl/_rels/workbook.xml.rels");
  if (!workbook || !rels) throw new WorkbookError("not_xlsx");
  const sheet = workbook.getElementsByTagNameNS(MAIN_NS, "sheet")[0];
  const id = sheet?.getAttributeNS(DOC_REL_NS, "id");
  if (!id) throw new WorkbookError("no_sheet");
  const rel = Array.from(rels.getElementsByTagNameNS(PKG_REL_NS, "Relationship")).find(
    (item) => item.getAttribute("Id") === id,
  );
  const target = rel?.getAttribute("Target");
  if (!target) throw new WorkbookError("no_sheet");
  return target.startsWith("/") ? target.slice(1) : `xl/${target}`;
}

/** Indeks kolom (A = 0) dari referensi sel seperti `C5`; `null` bila tidak ada. */
function columnOf(ref: string | null): number | null {
  const letters = ref?.match(/^[A-Z]+/)?.[0];
  if (!letters) return null;
  let index = 0;
  for (const letter of letters) index = index * 26 + (letter.charCodeAt(0) - 64);
  return index - 1;
}

function cellText(cell: Element, shared: string[]): string {
  const type = cell.getAttribute("t");
  const value = children(cell, "v")[0]?.textContent ?? "";
  switch (type) {
    case "s":
      return shared[Number(value)] ?? "";
    case "inlineStr": {
      const inline = children(cell, "is")[0];
      return inline ? richText(inline) : "";
    }
    case "e":
      return "";
    default:
      return value;
  }
}

/** Baris lembar pertama, urut nomor baris; baris tanpa teks dilewati. */
export async function readFirstSheet(data: WorkbookInput): Promise<SheetRow[]> {
  let zip: JSZip;
  try {
    zip = await JSZip.loadAsync(data);
  } catch {
    throw new WorkbookError("not_xlsx");
  }
  const sheet = await part(zip, await firstSheetPath(zip));
  if (!sheet) throw new WorkbookError("no_sheet");
  const sharedDoc = await part(zip, "xl/sharedStrings.xml");
  const shared = sharedDoc
    ? Array.from(sharedDoc.getElementsByTagNameNS(MAIN_NS, "si")).map(richText)
    : [];

  const rows: SheetRow[] = [];
  let previousRow = 0;
  for (const rowElement of Array.from(sheet.getElementsByTagNameNS(MAIN_NS, "row"))) {
    const row = Number(rowElement.getAttribute("r")) || previousRow + 1;
    previousRow = row;
    const cells: string[] = [];
    let previousColumn = -1;
    for (const cell of children(rowElement, "c")) {
      const column = columnOf(cell.getAttribute("r")) ?? previousColumn + 1;
      previousColumn = column;
      cells[column] = cellText(cell, shared);
    }
    const filled = Array.from(cells, (text) => text ?? "");
    if (filled.some((text) => text.trim() !== "")) rows.push({ row, cells: filled });
  }
  return rows;
}
