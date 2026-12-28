// Aturan statis FE §20.
import { readdirSync } from "node:fs";

import js from "@eslint/js";
import i18next from "eslint-plugin-i18next";
import jsxA11y from "eslint-plugin-jsx-a11y";
import reactHooks from "eslint-plugin-react-hooks";
import globals from "globals";
import tseslint from "typescript-eslint";

const BASE_UI = {
  group: ["@base-ui/react", "@base-ui/react/*"],
  message: "Pakai komponen dari @/shared/ui; @base-ui/react hanya boleh di src/shared/ui (FE §5).",
};
const TAILADMIN_DEMO = {
  group: ["@/components/*", "@/pages/*", "@/icons", "@/utils", "@/contexts/*", "@/i18n"],
  message: "Jalur demo TailAdmin tidak dipakai; shell ada di @/layouts/tailadmin (FE §5).",
};
const BROWSER_DIALOGS = ["alert", "confirm", "prompt"].map((name) => ({
  name,
  message: "Dialog bawaan browser dilarang; pakai ConfirmDialog/Dialog dari @/shared/ui (FE §1).",
}));

function listFeatures() {
  try {
    return readdirSync(new URL("./src/features", import.meta.url), { withFileTypes: true })
      .filter((entry) => entry.isDirectory())
      .map((entry) => entry.name);
  } catch {
    return [];
  }
}

/**
 * Satu blok per fitur: impor `@/features/<lain>` dilarang (FE §3).
 * @param {string[]} features
 * @returns {import("eslint").Linter.Config[]}
 */
export function featureBoundaries(features = listFeatures()) {
  return features.map((feature) => ({
    files: [`src/features/${feature}/**/*.{ts,tsx}`],
    rules: {
      "no-restricted-imports": [
        "error",
        {
          patterns: [
            BASE_UI,
            TAILADMIN_DEMO,
            {
              group: ["@/features/*", `!@/features/${feature}`, `!@/features/${feature}/**`],
              message: "Fitur tidak boleh mengimpor fitur lain; pindahkan ke @/shared (FE §3).",
            },
          ],
        },
      ],
    },
  }));
}

export default tseslint.config(
  {
    ignores: [
      "dist",
      "dev-dist",
      "coverage",
      "test-results",
      "playwright-report",
      "src/shared/types/api.d.ts",
    ],
  },
  js.configs.recommended,
  ...tseslint.configs.strict,
  {
    files: ["**/*.{ts,tsx}"],
    languageOptions: { globals: globals.browser },
    plugins: { "react-hooks": reactHooks },
    rules: {
      ...reactHooks.configs.flat.recommended.rules,
      "no-restricted-imports": ["error", { patterns: [BASE_UI, TAILADMIN_DEMO] }],
      "no-restricted-globals": ["error", ...BROWSER_DIALOGS],
      "no-restricted-properties": [
        "error",
        ...["window", "globalThis", "self"].flatMap((object) =>
          BROWSER_DIALOGS.map(({ name, message }) => ({ object, property: name, message })),
        ),
      ],
    },
  },
  { files: ["**/*.tsx"], ...jsxA11y.flatConfigs.recommended },
  {
    // Q-148 (a): sistem belum punya berkas takarir untuk audio dan video soal; guru menulis transkrip
    // di wacana. Hanya untuk pemutar ini; pemutar lain tetap wajib bertakarir.
    files: ["src/shared/lib/markdown/media-view.tsx"],
    rules: { "jsx-a11y/media-has-caption": "off" },
  },
  {
    files: ["src/features/**/*.{ts,tsx}", "src/areas/**/*.{ts,tsx}"],
    plugins: { i18next },
    rules: {
      "i18next/no-literal-string": [
        "error",
        {
          mode: "jsx-only",
          "jsx-attributes": {
            exclude: [
              "className",
              "data-testid",
              "[a-zA-Z]*Key",
              "to",
              "path",
              "href",
              "src",
              "type",
              "id",
              "key",
              "role",
              "htmlFor",
              "aria-hidden",
              "side",
              "align",
              "variant",
              "size",
              // Token HTML untuk browser dan pengelola password, bukan teks yang dibaca pengguna.
              "name",
              "autoComplete",
              "autoCapitalize",
            ],
          },
        },
      ],
    },
  },
  ...featureBoundaries(),
  {
    // shared/ui: tempat primitif Base UI (FE §5). Berkas dari registry shadcn mengekspor komponen
    // dan varian dari satu modul, sesuai bentuk aslinya.
    files: ["src/shared/ui/**/*.{ts,tsx}"],
    rules: {
      "no-restricted-imports": ["error", { patterns: [TAILADMIN_DEMO] }],
    },
  },
  {
    files: ["*.{js,mjs,ts}", "scripts/**/*.mjs"],
    languageOptions: { globals: globals.node },
  },
);
