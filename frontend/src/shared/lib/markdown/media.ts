// Aturan media di konten soal dan wacana (FE §16, Q-147 opsi a), diporting dari v1.6. Bedanya dengan
// v1.6: hanya `media:{id}` dari peta server yang dimuat, dan jenisnya dari awalan teks alternatif.

/** URL bertanda tangan per `media_id` (BE §14), seperti `media` di respons paper, soal, dan wacana. */
export type MediaUrls = Readonly<Record<string, string>>;

export type MediaKind = "image" | "audio" | "video";

export interface MediaLabel {
  kind: MediaKind;
  /** Judul atau teks alternatif tanpa awalan jenis dan lebar; kosong bila tidak ada. */
  title: string;
  /** Lebar dalam piksel. */
  width?: number;
}

const MEDIA_REF = "media:";

/** `Audio: judul`, `Video: judul|lebar`, atau `alt|lebar` untuk gambar. */
export function parseMediaLabel(alt: string | undefined): MediaLabel {
  const [text = "", size = ""] = (alt ?? "").split("|");
  const label = text.trim();
  const parsed = parseInt(size.trim(), 10);
  const width = parsed > 0 ? parsed : undefined;
  const prefix = /^(audio|video)(?::\s*|$)/i.exec(label);
  if (!prefix) return { kind: "image", title: label, width };
  return {
    kind: prefix[1]?.toLowerCase() === "audio" ? "audio" : "video",
    title: label.slice(prefix[0].length).trim(),
    width,
  };
}

export const isMediaRef = (url: string) => url.startsWith(MEDIA_REF);

/** URL dari server untuk `media:{id}`; `null` untuk alamat lain dan media yang tidak ada di peta. */
export function resolveMedia(ref: string | undefined, urls: MediaUrls): string | null {
  if (!ref || !isMediaRef(ref)) return null;
  const id = ref.slice(MEDIA_REF.length).toLowerCase();
  return Object.hasOwn(urls, id) ? (urls[id] ?? null) : null;
}

/** Tag `<audio>`, `<video>`, dan `<img>` mentah menjadi media Markdown, seperti v1.6. */
export function mediaTagsToMarkdown(content: string): string {
  return content
    .replace(
      /<audio[^>]*src=["']([^"']+)["'][^>]*>(?:<\/audio>)?/gi,
      (_tag, src: string) => `\n\n![Audio](${src})\n\n`,
    )
    .replace(
      /<video[^>]*src=["']([^"']+)["'][^>]*>(?:<\/video>)?/gi,
      (_tag, src: string) => `\n\n![Video](${src})\n\n`,
    )
    .replace(/<img[^>]*src=["']([^"']+)["'][^>]*>/gi, (tag, src: string) => {
      const alt = /alt=["']([^"']*)["']/i.exec(tag)?.[1] ?? "";
      const size = /(?:width=["']?(\d+)["']?|style=["'][^"']*width:\s*(\d+)px)/i.exec(tag);
      const width = size?.[1] ?? size?.[2];
      return `\n\n![${width ? `${alt}|${width}` : alt}](${src})\n\n`;
    });
}

/** ID gambar di konten, tanpa audio dan video, menurut urutan kemunculannya. */
export function imageIds(contents: Iterable<string>): string[] {
  const ids = new Set<string>();
  for (const content of contents) {
    for (const [, alt, id] of mediaTagsToMarkdown(content).matchAll(
      /!\[([^\]]*)\]\(\s*<?media:([^\s)>]+)/g,
    )) {
      if (id && parseMediaLabel(alt).kind === "image") ids.add(id.toLowerCase());
    }
  }
  return [...ids];
}
