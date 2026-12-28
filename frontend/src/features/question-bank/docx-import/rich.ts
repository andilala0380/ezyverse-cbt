// Teks satu baris dokumen Word beserta format, gambar, dan rumusnya. Aturan pengenalan v1.6 dicocokkan
// pada `text` (tanpa gambar, seperti `textContent` di v1.6), sedangkan isi soal diambil dengan `slice`
// pada posisi yang sama sehingga gambar dan pangkat ikut terbawa (Q-155 opsi a).
import { mediaMarkdown } from "../editor/markdown-edits";

export interface Style {
  bold?: boolean;
  italic?: boolean;
  vert?: "super" | "sub";
}

/** `path` = berkas gambar di dalam `.docx`; `null` bila gambarnya hanya ditautkan. */
export interface ImageRef {
  path: string | null;
  alt: string;
}

/** Isi yang tidak dapat diubah menjadi teks: rumus Equation Word dan simbol font khusus. */
export type Unreadable = "equation" | "symbol";

/** `gap` = spasi antara gambar dan teks di tepi baris; bukan bagian `text` agar pola tetap cocok. */
type Atom =
  { char: string; style: Style } | { image: ImageRef } | { unreadable: Unreadable } | { gap: true };

/** Rujukan gambar sementara di isi soal, diganti ID media setelah diunggah. */
const PLACEHOLDER = "docx-";
export const imageIdOf = (path: string) =>
  PLACEHOLDER + encodeURIComponent(path).replace(/\(/g, "%28").replace(/\)/g, "%29");
/** Mengganti rujukan sementara dengan ID media hasil unggah. */
export function replaceImages(content: string, ids: ReadonlyMap<string, string>): string {
  return content.replace(/\(media:docx-([^)]*)\)/g, (whole, path: string) => {
    const id = ids.get(decodeURIComponent(path));
    return id ? `(media:${id})` : whole;
  });
}

const LATEX_ESCAPES: Record<string, string> = {
  "\\": "\\backslash ",
  "~": "\\sim ",
  "^": "\\hat{}",
};
/** Isi pangkat atau indeks: angka, tanda, dan satu huruf apa adanya; selebihnya sebagai teks. */
function script(text: string): string {
  if (/^[\d\s+\-−=(),.]*[a-z]?[\d\s+\-−=(),.]*$/i.test(text)) return text.replace(/−/g, "-");
  return `\\text{${text.replace(/[\\~^]/g, (char) => LATEX_ESCAPES[char] ?? "").replace(/[{}$&%#_]/g, "\\$&")}}`;
}

/** Penanda format ditulis menempel pada teksnya; spasi di tepi dipindah ke luar. */
function wrap(text: string, mark: string): string {
  const [, before = "", inner = "", after = ""] = /^(\s*)([\s\S]*?)(\s*)$/.exec(text) ?? [];
  return inner ? `${before}${mark}${inner}${mark}${after}` : text;
}

function groups<T>(items: readonly T[], keyOf: (item: T) => unknown): T[][] {
  const result: T[][] = [];
  let previous: unknown;
  for (const item of items) {
    const key = keyOf(item);
    const current = result.at(-1);
    if (current && key === previous) current.push(item);
    else result.push([item]);
    previous = key;
  }
  return result;
}

const styleOf = (atom: Atom): Style => ("char" in atom ? atom.style : {});

export class Rich {
  readonly text: string;

  constructor(readonly atoms: readonly Atom[] = []) {
    this.text = atoms.map((atom) => ("char" in atom ? atom.char : "")).join("");
  }

  static of(text: string, style: Style = {}): Rich {
    return new Rich(text.split("").map((char) => ({ char, style })));
  }
  static image(image: ImageRef): Rich {
    return new Rich([{ image }]);
  }
  static unreadable(unreadable: Unreadable): Rich {
    return new Rich([{ unreadable }]);
  }
  static join(parts: readonly Rich[], separator = ""): Rich {
    const between = Rich.of(separator).atoms;
    return new Rich(parts.flatMap((part, at) => (at ? [...between, ...part.atoms] : part.atoms)));
  }

  /** Posisi atom huruf ke-`offset`; gambar tepat sebelum huruf itu ada di posisi yang lebih kecil. */
  private indexOf(offset: number): number {
    let seen = 0;
    for (const [index, atom] of this.atoms.entries()) {
      if (!("char" in atom)) continue;
      if (seen === offset) return index;
      seen += 1;
    }
    return this.atoms.length;
  }

  /** Potongan `text.slice(start, end)`, termasuk gambar di kedua tepinya. */
  slice(start: number, end = this.text.length): Rich {
    const from = start <= 0 ? 0 : this.indexOf(start - 1) + 1;
    return new Rich(
      this.atoms.slice(from, end >= this.text.length ? undefined : this.indexOf(end)),
    );
  }

  /** Membuang teks `start`–`end`; gambar di antaranya dipertahankan. */
  without(start: number, end: number): Rich {
    const [from, to] = [this.indexOf(start), this.indexOf(end)];
    return new Rich(this.atoms.filter((atom, at) => at < from || at >= to || !("char" in atom)));
  }

  /** Teks setelah `length` huruf pertama; gambar yang jangkarnya di depan label ikut terbawa. */
  after(length: number): Rich {
    return this.without(0, length);
  }

  /** Membuang spasi di kedua tepi teks; gambar di luar spasi itu, beserta jaraknya, dipertahankan. */
  trim(): Rich {
    const first = this.indexOf(this.text.length - this.text.trimStart().length);
    const last = this.indexOf(this.text.trimEnd().length - 1);
    const isImage = (atom: Atom) => "image" in atom;
    return new Rich(
      this.atoms.flatMap((atom, at): Atom[] => {
        if (!("char" in atom) || (at >= first && at <= last)) return [atom];
        const outside = at < first ? this.atoms.slice(0, at) : this.atoms.slice(at + 1);
        return outside.some(isImage) ? [{ gap: true }] : [];
      }),
    );
  }

  get images(): ImageRef[] {
    return this.atoms.flatMap((atom) => ("image" in atom ? [atom.image] : []));
  }
  get unreadable(): Unreadable[] {
    return this.atoms.flatMap((atom) => ("unreadable" in atom ? [atom.unreadable] : []));
  }
  /** Tidak ada teks, gambar, maupun rumus. */
  get blank(): boolean {
    return this.text.trim() === "" && this.atoms.every((atom) => "char" in atom);
  }

  /** `emphasis: false` membuang tebal dan miring, tetapi tidak pangkat, indeks, dan gambar. */
  markdown({ emphasis = true } = {}): string {
    let math = false;
    const plain = (text: string, rest: string) => {
      for (const [dollar] of text.matchAll(/(?<!\\)\$\$?/g)) {
        // `$` tunggal tanpa pasangan (misalnya harga) bukan awal rumus.
        math = math ? false : rest.includes(dollar) || text.split(dollar).length > 2;
      }
      return text;
    };
    const after = (atoms: readonly Atom[]) => {
      const last = atoms.at(-1);
      return new Rich(last ? this.atoms.slice(this.atoms.indexOf(last) + 1) : []).text;
    };
    const leaf = (atoms: Atom[]): string => {
      const first = atoms[0];
      if (!first) return "";
      if ("image" in first) {
        return atoms
          .map((atom) =>
            "image" in atom
              ? mediaMarkdown("image", imageIdOf(atom.image.path ?? ""), atom.image.alt)
              : "",
          )
          .join("");
      }
      if ("gap" in first) return " ";
      if (!("char" in first)) return "";
      if (!first.style.vert) return plain(new Rich(atoms).text, after(atoms));
      const scripts = groups(atoms, (atom) => styleOf(atom).vert).map((group) => {
        const mark = styleOf(group[0] as Atom).vert === "super" ? "^" : "_";
        return `${mark}{${script(new Rich(group).text.trim())}}`;
      });
      const latex = scripts.length > 2 ? scripts.join("{}") : scripts.join("");
      return math ? latex : `$${latex}$`;
    };
    const kind = (atom: Atom) =>
      "char" in atom ? (atom.style.vert ? "vert" : "text") : Object.keys(atom)[0];
    const leaves = (atoms: Atom[]) => groups(atoms, kind).map(leaf).join("");
    if (!emphasis) return leaves([...this.atoms]).trim();
    return groups(this.atoms, (atom) => Boolean(styleOf(atom).bold))
      .map((bold) => {
        const inner = groups(bold, (atom) => Boolean(styleOf(atom).italic))
          .map((italic) => {
            const text = leaves(italic);
            return styleOf(italic[0] as Atom).italic ? wrap(text, "*") : text;
          })
          .join("");
        return styleOf(bold[0] as Atom).bold ? wrap(inner, "**") : inner;
      })
      .join("")
      .trim();
  }
}
