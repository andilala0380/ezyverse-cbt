// Pembuat `.docx` sintetis untuk tes: hanya bagian WordprocessingML yang dibaca parser.
import JSZip from "jszip";

const NS = [
  'xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"',
  'xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math"',
  'xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"',
  'xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing"',
  'xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"',
  'xmlns:pic="http://schemas.openxmlformats.org/drawingml/2006/picture"',
  'xmlns:v="urn:schemas-microsoft-com:vml"',
  'xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006"',
].join(" ");
const REL = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const PKG = "http://schemas.openxmlformats.org/package/2006";

const escape = (text: string) =>
  text.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");

/** Potongan teks berformat; `properties` = isi `<w:rPr>`. */
export const run = (text: string, properties = "") =>
  `<w:r>${properties ? `<w:rPr>${properties}</w:rPr>` : ""}<w:t xml:space="preserve">${escape(text)}</w:t></w:r>`;
export const bold = (text: string) => run(text, "<w:b/>");
export const italic = (text: string) => run(text, "<w:i/>");
export const sup = (text: string) => run(text, '<w:vertAlign w:val="superscript"/>');
export const sub = (text: string) => run(text, '<w:vertAlign w:val="subscript"/>');
export const BREAK = "<w:r><w:br/></w:r>";
export const EQUATION = "<m:oMath><m:r><m:t>x+1</m:t></m:r></m:oMath>";
/** `id` = kunci di `images` milik `docx`. */
export const image = (id: string, alt = "") =>
  `<w:r><w:drawing><wp:inline><wp:docPr id="1" name="G" descr="${alt}"/><a:graphic><a:graphicData><pic:pic><pic:blipFill><a:blip r:embed="${id}"/></pic:blipFill></pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing></w:r>`;

/** Teks polos di-escape; potongan yang diawali `<` dipakai apa adanya. */
const content = (parts: string[]) =>
  parts.map((part) => (part.startsWith("<") ? part : run(part))).join("");
export const p = (...parts: string[]) => `<w:p>${content(parts)}</w:p>`;
/** Item daftar Word: `numId` 1 = angka, 2 = huruf, 3 = poin. */
export const item = (numId: 1 | 2 | 3, ...parts: string[]) =>
  `<w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="${numId}"/></w:numPr></w:pPr>${content(parts)}</w:p>`;
/** Sel berisi satu paragraf teks, atau paragraf yang sudah jadi. */
export const table = (...rows: string[][]) =>
  `<w:tbl>${rows
    .map(
      (cells) =>
        `<w:tr>${cells.map((cell) => `<w:tc>${cell.startsWith("<w:p") ? cell : p(cell)}</w:tc>`).join("")}</w:tr>`,
    )
    .join("")}</w:tbl>`;

const FORMATS = ["decimal", "upperLetter", "bullet"];
const NUMBERING = `<w:numbering ${NS}>${FORMATS.map(
  (format, at) =>
    `<w:abstractNum w:abstractNumId="${at}"><w:lvl w:ilvl="0"><w:numFmt w:val="${format}"/><w:lvlText w:val="%1."/></w:lvl></w:abstractNum>`,
).join(
  "",
)}${FORMATS.map((_, at) => `<w:num w:numId="${at + 1}"><w:abstractNumId w:val="${at}"/></w:num>`).join("")}</w:numbering>`;

export const PNG = new Uint8Array([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]);

export async function docx(
  body: string[],
  images: Record<string, { name: string; bytes: Uint8Array }> = {},
): Promise<Uint8Array> {
  const zip = new JSZip();
  const main = "application/vnd.openxmlformats-officedocument.wordprocessingml";
  zip.file(
    "[Content_Types].xml",
    `<Types xmlns="${PKG}/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Default Extension="png" ContentType="image/png"/><Override PartName="/word/document.xml" ContentType="${main}.document.main+xml"/><Override PartName="/word/numbering.xml" ContentType="${main}.numbering+xml"/></Types>`,
  );
  const relation = (id: string, type: string, target: string) =>
    `<Relationship Id="${id}" Type="${REL}/${type}" Target="${target}"/>`;
  zip.file(
    "_rels/.rels",
    `<Relationships xmlns="${PKG}/relationships">${relation("rId1", "officeDocument", "word/document.xml")}</Relationships>`,
  );
  zip.file(
    "word/_rels/document.xml.rels",
    `<Relationships xmlns="${PKG}/relationships">${relation("rNum", "numbering", "numbering.xml")}${Object.entries(
      images,
    )
      .map(([id, { name }]) => relation(id, "image", `media/${name}`))
      .join("")}</Relationships>`,
  );
  zip.file("word/numbering.xml", NUMBERING);
  for (const { name, bytes } of Object.values(images)) zip.file(`word/media/${name}`, bytes);
  zip.file("word/document.xml", `<w:document ${NS}><w:body>${body.join("")}</w:body></w:document>`);
  return zip.generateAsync({ type: "uint8array" });
}
