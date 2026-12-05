// Anggaran bundle JS awal per area, gzip (FE §4, PRD 10.1). Membaca `dist/.vite/manifest.json`;
// gagal bila anggaran terlampaui. Jalankan setelah `pnpm build`.
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { gzipSync } from "node:zlib";

import { chunkClosure, ROUTE_ENTRIES } from "./bundle-graph.mjs";

const KB = 1024;
/** `null` = hanya dilaporkan. */
const BUDGETS = [
  { route: "/exam", keys: [ROUTE_ENTRIES.shell, ROUTE_ENTRIES.exam], limit: 250 * KB },
  { route: "/login", keys: [ROUTE_ENTRIES.shell, ROUTE_ENTRIES.login], limit: null },
  { route: "/admin", keys: [ROUTE_ENTRIES.shell, ROUTE_ENTRIES.admin], limit: 450 * KB },
  { route: "/platform", keys: [ROUTE_ENTRIES.shell, ROUTE_ENTRIES.platform], limit: null },
];

const dist = join(import.meta.dirname, "..", "dist");
const manifest = JSON.parse(readFileSync(join(dist, ".vite", "manifest.json"), "utf8"));
/** @param {string} file */
const gzipSize = (file) => gzipSync(readFileSync(join(dist, file)), { level: 9 }).length;

let failed = false;
for (const { route, keys, limit } of BUDGETS) {
  const { js } = chunkClosure(manifest, keys);
  const total = [...js].reduce((sum, file) => sum + gzipSize(file), 0);
  const over = limit !== null && total >= limit;
  failed ||= over;
  const budget = limit === null ? "tanpa anggaran" : `anggaran < ${limit / KB} KB`;
  console.log(
    `${over ? "GAGAL" : "ok   "} ${route.padEnd(10)} ${(total / KB).toFixed(1).padStart(7)} KB gzip (${budget}, ${js.size} chunk)`,
  );
}
if (failed) {
  console.error("size-check: anggaran bundle FE §4 terlampaui");
  process.exit(1);
}
