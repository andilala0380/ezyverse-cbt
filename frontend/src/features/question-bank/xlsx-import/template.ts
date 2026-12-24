// Template import Excel soal (Q-137 opsi a): judul kolom dan satu contoh sintetis per tipe soal.
// Dibuat di browser dengan JSZip (sel inline string), jadi tidak ada berkas biner di repositori.
import JSZip from "jszip";

import { COLUMNS } from "./parse";

export const XLSX_MIME = "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet";

type Example = Partial<Record<(typeof COLUMNS)[number], string>>;

/** Contoh sintetis, satu per tipe, dalam urutan template. */
export const TEMPLATE_EXAMPLES: Example[] = [
  {
    tipe: "PG",
    soal: "Ibu kota Indonesia adalah …",
    opsi_a: "Jakarta",
    opsi_b: "Bandung",
    opsi_c: "Surabaya",
    kunci: "A",
    bobot: "1",
  },
  {
    tipe: "PGK",
    soal: "Manakah yang termasuk bilangan prima?",
    opsi_a: "2",
    opsi_b: "4",
    opsi_c: "5",
    opsi_d: "9",
    kunci: "A,C",
  },
  { tipe: "BS", soal: "Air mendidih pada 100 °C di permukaan laut.", kunci: "A" },
  {
    tipe: "BSM",
    soal: "Tentukan benar atau salah setiap pernyataan berikut.",
    opsi_a: "Matahari terbit di timur.",
    opsi_b: "Bulan adalah planet.",
    kunci: "B,S",
  },
  {
    tipe: "JODOH",
    soal: "Jodohkan negara dengan ibu kotanya.",
    opsi_a: "Jepang = Tokyo",
    opsi_b: "Prancis = Paris",
  },
  {
    tipe: "URAIAN",
    soal: "Jelaskan proses fotosintesis.",
    bobot: "5",
    pembahasan: "Menyebut cahaya, klorofil, air, dan karbon dioksida.",
  },
];

function escape(text: string): string {
  return text
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;");
}

/** Huruf kolom Excel untuk indeks mulai 0 (cukup sampai Z, template berisi 15 kolom). */
function columnName(index: number): string {
  return String.fromCharCode(65 + index);
}

function rowXml(row: number, values: string[]): string {
  const cells = values
    .map((value, index) =>
      value === ""
        ? ""
        : `<c r="${columnName(index)}${row}" t="inlineStr"><is><t xml:space="preserve">${escape(value)}</t></is></c>`,
    )
    .join("");
  return `<row r="${row}">${cells}</row>`;
}

const XML_HEAD = '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>';

function sheetXml(): string {
  const rows = [
    rowXml(1, [...COLUMNS]),
    ...TEMPLATE_EXAMPLES.map((example, index) =>
      rowXml(
        index + 2,
        COLUMNS.map((column) => example[column] ?? ""),
      ),
    ),
  ];
  return `${XML_HEAD}<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData>${rows.join("")}</sheetData></worksheet>`;
}

/** Berkas `.xlsx` template, siap diunduh. */
export async function createQuestionTemplate(): Promise<Blob> {
  const zip = new JSZip();
  zip.file(
    "[Content_Types].xml",
    `${XML_HEAD}<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/><Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/></Types>`,
  );
  zip.file(
    "_rels/.rels",
    `${XML_HEAD}<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/></Relationships>`,
  );
  zip.file(
    "xl/workbook.xml",
    `${XML_HEAD}<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="Soal" sheetId="1" r:id="rId1"/></sheets></workbook>`,
  );
  zip.file(
    "xl/_rels/workbook.xml.rels",
    `${XML_HEAD}<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/></Relationships>`,
  );
  zip.file("xl/worksheets/sheet1.xml", sheetXml());
  return zip.generateAsync({ type: "blob", mimeType: XLSX_MIME });
}
