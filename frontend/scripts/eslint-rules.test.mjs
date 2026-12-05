// @vitest-environment node
// Kontrol negatif aturan FE §20: setiap aturan harus benar-benar menolak contoh pelanggaran.
import { ESLint } from "eslint";
import { describe, expect, it } from "vitest";

import config, { featureBoundaries } from "../eslint.config.js";

const eslint = new ESLint({
  cwd: new URL("..", import.meta.url).pathname,
  overrideConfigFile: true,
  // Konfigurasi typescript-eslint dan ESLint memakai tipe Config yang berbeda, isinya sama.
  overrideConfig: /** @type {import("eslint").Linter.Config[]} */ (
    /** @type {unknown} */ ([...config, ...featureBoundaries(["exams", "students"])])
  ),
});

/**
 * @param {string} filePath
 * @param {string} code
 */
async function ruleIds(filePath, code) {
  const [result] = await eslint.lintText(code, { filePath });
  return (result?.messages ?? []).map((m) => m.ruleId ?? m.message);
}

describe("aturan ESLint FE §20", () => {
  it("@base-ui/react dilarang di luar shared/ui", async () => {
    const code = 'import { Dialog } from "@base-ui/react/dialog";\nexport const x = Dialog;\n';
    expect(await ruleIds("src/features/exams/a.ts", code)).toContain("no-restricted-imports");
    expect(await ruleIds("src/areas/admin/a.ts", code)).toContain("no-restricted-imports");
    expect(await ruleIds("src/layouts/tailadmin/a.ts", code)).toContain("no-restricted-imports");
    expect(await ruleIds("src/shared/ui/a.ts", code)).not.toContain("no-restricted-imports");
  });

  it("jalur demo TailAdmin dilarang", async () => {
    const code = 'import { cn } from "@/utils";\nexport const x = cn;\n';
    expect(await ruleIds("src/areas/admin/a.ts", code)).toContain("no-restricted-imports");
  });

  it("impor antar-fitur dilarang, impor di dalam fitur sendiri boleh", async () => {
    const other = 'import { api } from "@/features/students/api";\nexport const x = api;\n';
    const own = 'import { api } from "@/features/exams/api";\nexport const x = api;\n';
    expect(await ruleIds("src/features/exams/a.ts", other)).toContain("no-restricted-imports");
    expect(await ruleIds("src/features/exams/a.ts", own)).not.toContain("no-restricted-imports");
  });

  it("alert, confirm, prompt dilarang", async () => {
    expect(await ruleIds("src/shared/lib/a.ts", 'alert("x");\n')).toContain(
      "no-restricted-globals",
    );
    expect(await ruleIds("src/shared/lib/a.ts", 'window.confirm("x");\n')).toContain(
      "no-restricted-properties",
    );
  });

  it("string literal JSX dilarang di features/ dan areas/, kecuali kelas CSS dan data-testid", async () => {
    // Nama komponen bukan huruf kapital semua: plugin melewati `const A_B = "…"` sebagai konstanta.
    const bad = "export function Sapaan() {\n  return <p>Halo semua</p>;\n}\n";
    const ok =
      'export function Sapaan({ t }: { t: (k: string) => string }) {\n  return <p className="p-2" data-testid="halo">{t("common.app.name")}</p>;\n}\n';
    expect(await ruleIds("src/areas/exam/A.tsx", bad)).toContain("i18next/no-literal-string");
    expect(await ruleIds("src/features/exams/A.tsx", bad)).toContain("i18next/no-literal-string");
    expect(await ruleIds("src/areas/exam/A.tsx", ok)).not.toContain("i18next/no-literal-string");
  });

  it("aturan jsx-a11y aktif", async () => {
    const code = "export const A = () => <img src='/a.png' />;\n";
    expect(await ruleIds("src/shared/ui/A.tsx", code)).toContain("jsx-a11y/alt-text");
  });
});
