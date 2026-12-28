// @vitest-environment node
import { describe, expect, it } from "vitest";

import {
  chunkClosure,
  forbiddenModules,
  MARKDOWN_CHUNK,
  OFFLINE_CHUNK,
  precacheFiles,
} from "./bundle-graph.mjs";

describe("chunkClosure", () => {
  it("mengikuti impor statis, bukan impor dinamis", () => {
    const manifest = {
      "index.html": { file: "assets/index.js", imports: ["_shared.js"], css: ["assets/index.css"] },
      "_shared.js": { file: "assets/shared.js" },
      "src/areas/exam/index.tsx": { file: "assets/exam.js", imports: ["index.html"] },
      "src/areas/admin/index.tsx": { file: "assets/admin.js", imports: ["_tailadmin.js"] },
      "_tailadmin.js": { file: "assets/tailadmin.js" },
    };
    const { js, css } = chunkClosure(manifest, ["index.html", "src/areas/exam/index.tsx"]);
    expect([...js].sort()).toEqual(["assets/exam.js", "assets/index.js", "assets/shared.js"]);
    expect([...css]).toEqual(["assets/index.css"]);
  });

  it("kunci yang tidak ada di manifest adalah galat", () => {
    expect(() => chunkClosure({}, ["index.html"])).toThrow(/index.html/);
  });
});

describe("precacheFiles", () => {
  const manifest = {
    "index.html": { file: "assets/index.js", css: ["assets/index.css"] },
    "src/areas/exam/index.tsx": { file: "assets/exam.js", imports: ["index.html"] },
    "src/areas/public/LoginPage.tsx": { file: "assets/login.js", imports: ["index.html"] },
    "src/areas/admin/index.tsx": { file: "assets/admin.js", imports: ["index.html"] },
  };
  const base = ["assets/exam.js", "assets/index.css", "assets/index.js", "assets/login.js"];

  it("shell, /exam, dan /login; renderer belum dipakai halaman mana pun", () => {
    expect([...precacheFiles(manifest)].sort()).toEqual(base);
  });

  it("database ujian ikut disimpan", () => {
    const files = precacheFiles({ ...manifest, [OFFLINE_CHUNK]: { file: "assets/exam-db.js" } });
    expect([...files].sort()).toEqual(["assets/exam-db.js", ...base].sort());
  });

  it("renderer soal beserta CSS dan fon woff2-nya ikut disimpan", () => {
    const files = precacheFiles({
      ...manifest,
      [MARKDOWN_CHUNK]: {
        file: "assets/markdown.js",
        imports: ["index.html"],
        css: ["assets/markdown.css"],
        assets: ["assets/KaTeX_Main.woff2", "assets/KaTeX_Main.woff", "assets/KaTeX_Main.ttf"],
      },
    });
    expect([...files].sort()).toEqual(
      ["assets/KaTeX_Main.woff2", "assets/markdown.css", "assets/markdown.js", ...base].sort(),
    );
  });
});

describe("forbiddenModules", () => {
  const bundle = {
    "index.js": { type: "chunk", isEntry: true, imports: [], moduleIds: ["/w/src/main.tsx"] },
    "exam.js": {
      type: "chunk",
      facadeModuleId: "/w/src/areas/exam/index.tsx",
      imports: ["index.js", "leak.js"],
      moduleIds: ["/w/src/areas/exam/index.tsx"],
    },
    "leak.js": {
      type: "chunk",
      imports: [],
      moduleIds: ["/w/src/layouts/tailadmin/AppLayout.tsx"],
    },
    "admin.js": {
      type: "chunk",
      facadeModuleId: "/w/src/areas/admin/index.tsx",
      imports: [],
      moduleIds: ["/w/node_modules/.pnpm/apexcharts@5/node_modules/apexcharts/dist/a.js"],
    },
    "style.css": { type: "asset" },
  };

  it("menemukan modul terlarang yang dimuat /exam", () => {
    expect(forbiddenModules(bundle, ["src/areas/exam/index.tsx"])).toEqual([
      "leak.js: /w/src/layouts/tailadmin/AppLayout.tsx",
    ]);
  });

  it("KaTeX di chunk awal /exam menggagalkan build", () => {
    const katex = "/w/node_modules/.pnpm/katex@0.19.3/node_modules/katex/dist/katex.mjs";
    const leaky = { ...bundle, "leak.js": { ...bundle["leak.js"], moduleIds: [katex] } };
    expect(forbiddenModules(leaky, ["src/areas/exam/index.tsx"])).toEqual([`leak.js: ${katex}`]);
  });

  it("chunk area lain tidak diperiksa", () => {
    const clean = { ...bundle, "exam.js": { ...bundle["exam.js"], imports: ["index.js"] } };
    expect(forbiddenModules(clean, ["src/areas/exam/index.tsx"])).toEqual([]);
  });
});
