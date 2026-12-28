// Graf chunk dari manifest Vite (`build.manifest`), dipakai `size-check.mjs` (FE §4) dan daftar
// precache PWA (FE §12).

/** Kunci manifest untuk entri dan setiap area. */
export const ROUTE_ENTRIES = {
  shell: "index.html",
  exam: "src/areas/exam/index.tsx",
  login: "src/areas/public/LoginPage.tsx",
  admin: "src/areas/admin/index.tsx",
  platform: "src/areas/platform/index.tsx",
};

/**
 * Berkas yang dimuat saat sebuah kunci dibuka: chunk itu dan semua impor statisnya (rekursif),
 * tanpa impor dinamis.
 * @param {Record<string, {file: string, imports?: string[], css?: string[]}>} manifest
 * @param {string[]} keys
 * @returns {{js: Set<string>, css: Set<string>}}
 */
export function chunkClosure(manifest, keys) {
  const js = new Set();
  const css = new Set();
  const seen = new Set();
  const stack = [...keys];
  while (stack.length > 0) {
    const key = /** @type {string} */ (stack.pop());
    if (seen.has(key)) continue;
    seen.add(key);
    const chunk = manifest[key];
    if (!chunk) throw new Error(`manifest tidak memuat ${key}`);
    if (chunk.file.endsWith(".js")) js.add(chunk.file);
    for (const file of chunk.css ?? []) css.add(file);
    stack.push(...(chunk.imports ?? []));
  }
  return { js, css };
}

/** Renderer soal dimuat dinamis (FE §4) tetapi harus ada saat offline (Q-147, ADR-0015). */
export const MARKDOWN_CHUNK = "src/shared/lib/markdown/markdown-content.tsx";

/** Database ujian (Dexie) dimuat dinamis tetapi harus ada saat offline (FE §11.3, ADR-0017). */
export const OFFLINE_CHUNK = "src/shared/lib/offline/exam-db.ts";

/**
 * Berkas `assets/` untuk precache PWA (FE §12): shell, `/exam`, dan `/login`, serta database ujian dan
 * renderer soal beserta fon KaTeX bila sudah dipakai sebuah halaman.
 * @param {Record<string, {file: string, imports?: string[], css?: string[], assets?: string[]}>} manifest
 * @returns {Set<string>}
 */
export function precacheFiles(manifest) {
  const { js, css } = chunkClosure(manifest, [
    ROUTE_ENTRIES.shell,
    ROUTE_ENTRIES.exam,
    ROUTE_ENTRIES.login,
    ...[MARKDOWN_CHUNK, OFFLINE_CHUNK].filter((chunk) => chunk in manifest),
  ]);
  const fonts = (manifest[MARKDOWN_CHUNK]?.assets ?? []).filter((file) => file.endsWith(".woff2"));
  return new Set([...js, ...css, ...fonts]);
}

/** Modul yang tidak boleh dimuat `/exam` dan `/login` (FE §4). Id modul dinormalkan ke `/`. */
export const EXAM_FORBIDDEN = [
  /\/src\/layouts\/tailadmin\//,
  /\/src\/shared\/ui\/sidebar\.tsx$/,
  /\/node_modules\/.*\/(apexcharts|react-apexcharts)\//,
  /\/node_modules\/.*\/docx\//,
  /\/node_modules\/.*\/jszip\//,
  /\/node_modules\/.*\/@tanstack\/(react-)?table/,
  /\/node_modules\/.*\/(katex|react-markdown|dexie)\//,
];

/** @param {string} id */
const normalize = (id) => id.replaceAll("\\", "/");

/**
 * Modul terlarang di chunk yang dimuat area tertentu, dari bundle Rollup/Rolldown
 * (`generateBundle`). `entryModules` = akhiran id modul area, misalnya `src/areas/exam/index.tsx`.
 * @param {Record<string, {type: string, isEntry?: boolean, facadeModuleId?: string | null, imports?: string[], moduleIds?: string[]}>} bundle
 * @param {string[]} entryModules
 * @param {RegExp[]} forbidden
 * @returns {string[]}
 */
export function forbiddenModules(bundle, entryModules, forbidden = EXAM_FORBIDDEN) {
  const chunks = Object.entries(bundle).filter(([, item]) => item.type === "chunk");
  const roots = chunks
    .filter(
      ([, chunk]) =>
        chunk.isEntry ||
        entryModules.some((suffix) => normalize(chunk.facadeModuleId ?? "").endsWith(suffix)),
    )
    .map(([name]) => name);
  const seen = new Set();
  const stack = [...roots];
  const hits = [];
  while (stack.length > 0) {
    const name = /** @type {string} */ (stack.pop());
    if (seen.has(name)) continue;
    seen.add(name);
    const chunk = bundle[name];
    if (!chunk) continue;
    for (const id of chunk.moduleIds ?? []) {
      if (forbidden.some((re) => re.test(normalize(id)))) hits.push(`${name}: ${id}`);
    }
    stack.push(...(chunk.imports ?? []));
  }
  return hits;
}
