// Pembaca .docx minimal (FE §18): berkas dibuka dengan JSZip dan `word/document.xml` dibaca dengan
// DOMParser. Hasilnya paragraf menurut urutan dokumen, dengan perlakuan yang sama seperti konversi
// di v1.6: paragraf bernomor/berpoin Word = item daftar, ganti baris = paragraf baru, teks yang
// dihapus lewat Lacak Perubahan diabaikan.
import JSZip from "jszip";

import { DOC_REL_NS, PKG_REL_NS, xmlPart } from "../ooxml";
import { Rich, type Style } from "./rich";
import { symbolChar } from "./symbols";

const W = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const M = "http://schemas.openxmlformats.org/officeDocument/2006/math";
const A = "http://schemas.openxmlformats.org/drawingml/2006/main";
const WP = "http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing";
const V = "urn:schemas-microsoft-com:vml";

/** Berkas bukan dokumen Word yang dapat dibaca. */
export class DocxError extends Error {
  constructor() {
    super("not_docx");
    this.name = "DocxError";
  }
}

/** Item daftar Word; `number` = nomor yang dibuat Word untuk daftar angka tingkat pertama. */
export interface ListItem {
  number: number | null;
}

export interface Line {
  content: Rich;
  list: ListItem | null;
}

/** Baris tabel: sel berisi paragraf. */
export type Cell = Line[];
export interface Table {
  rows: Cell[][];
}

export type Block = Line | Table;

export interface WordDocument {
  blocks: Block[];
  /** Isi berkas gambar di dalam `.docx`. */
  image: (path: string) => Promise<Uint8Array<ArrayBuffer> | null>;
}

const named = (element: Element, ns: string, name: string) =>
  element.namespaceURI === ns && element.localName === name;
const child = (element: Element | undefined, name: string): Element | undefined =>
  element && Array.from(element.children).find((item) => named(item, W, name));
const val = (element: Element | undefined) => element?.getAttributeNS(W, "val") ?? null;
const on = (element: Element | undefined) =>
  element !== undefined && !["0", "false", "off", "none"].includes(val(element) ?? "true");

/** Per `numId`: tingkat daftar → apakah penomorannya angka (1, 2, 3). */
type Numbering = Map<string, Map<string, boolean>>;

function readNumbering(doc: Document | null): Numbering {
  const levels = new Map<string, ReturnType<typeof levelsOf>>();
  const styles = new Map<string, string>();
  const links = new Map<string, string>();
  const levelsOf = (abstract: Element) =>
    new Map(
      Array.from(abstract.getElementsByTagNameNS(W, "lvl")).map((level) => {
        const format = val(child(level, "numFmt"));
        const decimal = format === "decimal" || format === "decimalZero";
        return [level.getAttributeNS(W, "ilvl") ?? "0", decimal] as const;
      }),
    );
  for (const abstract of Array.from(doc?.getElementsByTagNameNS(W, "abstractNum") ?? [])) {
    const id = abstract.getAttributeNS(W, "abstractNumId") ?? "";
    levels.set(id, levelsOf(abstract));
    const style = val(child(abstract, "styleLink"));
    const link = val(child(abstract, "numStyleLink"));
    if (style) styles.set(style, id);
    if (link) links.set(id, link);
  }
  const numbering: Numbering = new Map();
  for (const num of Array.from(doc?.getElementsByTagNameNS(W, "num") ?? [])) {
    const id = val(child(num, "abstractNumId")) ?? "";
    const target = styles.get(links.get(id) ?? "") ?? id;
    numbering.set(num.getAttributeNS(W, "numId") ?? "", levels.get(target) ?? new Map());
  }
  return numbering;
}

interface ParagraphStyle {
  heading: boolean;
  numId: string | null;
  level: string | null;
}

function readStyles(doc: Document | null): Map<string, ParagraphStyle> {
  return new Map(
    Array.from(doc?.getElementsByTagNameNS(W, "style") ?? []).map((style) => {
      const num = child(child(style, "pPr"), "numPr");
      return [
        style.getAttributeNS(W, "styleId") ?? "",
        {
          heading: /^heading [1-6]$/i.test(val(child(style, "name")) ?? ""),
          numId: val(child(num, "numId")),
          level: val(child(num, "ilvl")),
        },
      ];
    }),
  );
}

class Reader {
  /** Nomor terakhir daftar angka tingkat pertama per `numId`. */
  private readonly counters = new Map<string, number>();

  constructor(
    private readonly relations: ReadonlyMap<string, string>,
    private readonly numbering: Numbering,
    private readonly styles: ReadonlyMap<string, ParagraphStyle>,
  ) {}

  blocks(parent: Element): Block[] {
    return Array.from(parent.children).flatMap((element): Block[] => {
      if (named(element, W, "p")) return this.paragraph(element);
      if (named(element, W, "tbl")) return [this.table(element)];
      if (named(element, W, "sdt")) {
        const content = child(element, "sdtContent");
        return content ? this.blocks(content) : [];
      }
      if (["ins", "moveTo", "customXml", "smartTag"].some((name) => named(element, W, name))) {
        return this.blocks(element);
      }
      return named(element, M, "oMathPara")
        ? [{ content: Rich.unreadable("equation"), list: null }]
        : [];
    });
  }

  private table(element: Element): Table {
    const rows = (parent: Element): Element[] =>
      Array.from(parent.children).flatMap((item) =>
        named(item, W, "tr")
          ? [item]
          : named(item, W, "sdt") || named(item, W, "sdtContent") || named(item, W, "ins")
            ? rows(item)
            : [],
      );
    const cells = (parent: Element): Element[] =>
      Array.from(parent.children).flatMap((item) =>
        named(item, W, "tc")
          ? [item]
          : named(item, W, "sdt") || named(item, W, "sdtContent")
            ? cells(item)
            : [],
      );
    return {
      rows: rows(element).map((row) =>
        cells(row).map((cell) =>
          this.blocks(cell).flatMap((block) => ("rows" in block ? flatten(block) : [block])),
        ),
      ),
    };
  }

  private listOf(properties: Element | undefined): ListItem | null {
    const style = this.styles.get(val(child(properties, "pStyle")) ?? "");
    if (style?.heading) return null;
    const own = child(properties, "numPr");
    const numId = val(child(own, "numId")) ?? style?.numId;
    if (!numId || numId === "0") return null;
    const level = val(child(own, "ilvl")) ?? style?.level ?? "0";
    const decimal = this.numbering.get(numId)?.get(level);
    if (decimal === undefined || Number(level) > 4) return null;
    if (!decimal || level !== "0") return { number: null };
    const number = (this.counters.get(numId) ?? 0) + 1;
    this.counters.set(numId, number);
    return { number };
  }

  private paragraph(element: Element): Line[] {
    const lines: Rich[][] = [[]];
    const nested: Line[] = [];
    this.inline(element, {}, lines, nested);
    const list = lines.some((parts) => parts.some((part) => !part.blank))
      ? this.listOf(child(element, "pPr"))
      : null;
    return [
      ...lines.map((parts, at) => ({ content: Rich.join(parts), list: at === 0 ? list : null })),
      ...nested,
    ];
  }

  private inline(parent: Element, style: Style, lines: Rich[][], nested: Line[]): void {
    const push = (rich: Rich) => lines.at(-1)?.push(rich);
    const deeper = (element: Element, next = style) => this.inline(element, next, lines, nested);
    for (const element of Array.from(parent.children)) {
      if (element.namespaceURI === M) {
        push(Rich.unreadable("equation"));
      } else if (element.localName === "AlternateContent") {
        const options = Array.from(element.children);
        const chosen = options.find((item) => item.localName === "Fallback") ?? options[0];
        if (chosen) deeper(chosen);
      } else if (named(element, V, "imagedata")) {
        push(this.image(element.getAttributeNS(DOC_REL_NS, "id"), element.getAttribute("title")));
      } else if (element.namespaceURI === V) {
        deeper(element);
      } else if (element.namespaceURI === WP) {
        this.drawing(element, push);
      } else if (element.namespaceURI === W) {
        switch (element.localName) {
          case "r":
            deeper(element, runStyle(element));
            break;
          case "t":
            push(Rich.of(element.textContent ?? "", style));
            break;
          case "tab":
            push(Rich.of("\t", style));
            break;
          case "noBreakHyphen":
            push(Rich.of("\u2011", style));
            break;
          case "sym": {
            const char = symbolChar(
              element.getAttributeNS(W, "font") ?? "",
              element.getAttributeNS(W, "char") ?? "",
            );
            push(char === null ? Rich.unreadable("symbol") : Rich.of(char, style));
            break;
          }
          case "br":
            if ((element.getAttributeNS(W, "type") ?? "textWrapping") === "textWrapping") {
              lines.push([]);
            }
            break;
          case "cr":
            lines.push([]);
            break;
          case "txbxContent":
            nested.push(
              ...this.blocks(element).flatMap((block) =>
                "rows" in block ? flatten(block) : [block],
              ),
            );
            break;
          case "ins":
          case "moveTo":
          case "hyperlink":
          case "smartTag":
          case "fldSimple":
          case "customXml":
          case "sdt":
          case "sdtContent":
          case "drawing":
          case "pict":
          case "object":
            deeper(element);
            break;
        }
      }
    }
  }

  private drawing(element: Element, push: (rich: Rich) => void): void {
    const properties = element.getElementsByTagNameNS(WP, "docPr")[0];
    const alt = properties?.getAttribute("descr") || properties?.getAttribute("title") || null;
    for (const blip of Array.from(element.getElementsByTagNameNS(A, "blip"))) {
      push(this.image(blip.getAttributeNS(DOC_REL_NS, "embed"), alt));
    }
  }

  private image(id: string | null, alt: string | null): Rich {
    return Rich.image({ path: this.relations.get(id ?? "") ?? null, alt: alt?.trim() ?? "" });
  }
}

function runStyle(run: Element): Style {
  const properties = child(run, "rPr");
  const vert = val(child(properties, "vertAlign"));
  return {
    bold: on(child(properties, "b")) || val(child(properties, "rStyle")) === "Strong",
    italic: on(child(properties, "i")),
    vert: vert === "superscript" ? "super" : vert === "subscript" ? "sub" : undefined,
  };
}

/** Semua paragraf tabel menurut urutan dokumen. */
export const flatten = (table: Table): Line[] => table.rows.flat(2);

/** `../media/a.png` relatif terhadap folder bagian utama; target absolut diawali `/`. */
function resolve(folder: string, target: string): string {
  const path: string[] = target.startsWith("/") ? [] : folder.split("/").filter(Boolean);
  for (const step of target.split("/")) {
    if (step === "..") path.pop();
    else if (step && step !== ".") path.push(step);
  }
  return path.join("/");
}

export async function readDocument(data: ArrayBuffer | Uint8Array | Blob): Promise<WordDocument> {
  const invalid = () => new DocxError();
  const zip = await JSZip.loadAsync(data).catch(() => {
    throw invalid();
  });
  const relationsOf = async (path: string) =>
    Array.from(
      (await xmlPart(zip, path, invalid))?.getElementsByTagNameNS(PKG_REL_NS, "Relationship") ?? [],
    );
  const main = (await relationsOf("_rels/.rels")).find((item) =>
    item.getAttribute("Type")?.endsWith("/officeDocument"),
  );
  const path = resolve("", main?.getAttribute("Target") ?? "word/document.xml");
  const folder = path.split("/").slice(0, -1).join("/");
  const file = path.split("/").at(-1);
  const body = (await xmlPart(zip, path, invalid))?.getElementsByTagNameNS(W, "body")[0];
  if (!body) throw invalid();
  const relations = new Map(
    (await relationsOf(`${folder}/_rels/${file}.rels`))
      .filter((item) => item.getAttribute("TargetMode") !== "External")
      .map((item) => [
        item.getAttribute("Id") ?? "",
        resolve(folder, item.getAttribute("Target") ?? ""),
      ]),
  );
  const reader = new Reader(
    relations,
    readNumbering(await xmlPart(zip, `${folder}/numbering.xml`, invalid)),
    readStyles(await xmlPart(zip, `${folder}/styles.xml`, invalid)),
  );
  return {
    blocks: reader.blocks(body),
    image: async (target) => {
      const buffer = await zip.file(target)?.async("arraybuffer");
      return buffer ? new Uint8Array(buffer) : null;
    },
  };
}
