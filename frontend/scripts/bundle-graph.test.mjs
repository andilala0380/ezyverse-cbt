// @vitest-environment node
import { describe, expect, it } from "vitest";

import { chunkClosure, forbiddenModules } from "./bundle-graph.mjs";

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

  it("chunk area lain tidak diperiksa", () => {
    const clean = { ...bundle, "exam.js": { ...bundle["exam.js"], imports: ["index.js"] } };
    expect(forbiddenModules(clean, ["src/areas/exam/index.tsx"])).toEqual([]);
  });
});
