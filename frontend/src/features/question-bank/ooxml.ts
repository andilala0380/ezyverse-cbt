// Dasar bersama pembaca dan pembuat berkas Office (`.xlsx`, `.docx`): ZIP berisi XML.
import type JSZip from "jszip";

export const DOC_REL_NS = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
export const PKG_REL_NS = "http://schemas.openxmlformats.org/package/2006/relationships";
export const XML_HEAD = '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>';

export function escapeXml(text: string): string {
  return text
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;");
}

/** Bagian XML di dalam berkas; `null` bila tidak ada, `invalid()` dilempar bila bukan XML. */
export async function xmlPart(
  zip: JSZip,
  path: string,
  invalid: () => Error,
): Promise<Document | null> {
  const file = zip.file(path);
  if (!file) return null;
  const doc = new DOMParser().parseFromString(await file.async("string"), "application/xml");
  if (doc.getElementsByTagName("parsererror").length > 0) throw invalid();
  return doc;
}
