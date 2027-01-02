import { readFileSync } from "node:fs";
import { fileURLToPath, URL } from "node:url";

import tailwindcss from "@tailwindcss/vite";
import react from "@vitejs/plugin-react";
import type { Plugin } from "vite";
import { VitePWA, type VitePWAOptions } from "vite-plugin-pwa";
import { defineConfig } from "vitest/config";

import { forbiddenModules, precacheFiles, ROUTE_ENTRIES } from "./scripts/bundle-graph.mjs";

const pkg = JSON.parse(readFileSync(new URL("./package.json", import.meta.url), "utf8")) as {
  version: string;
};
const src = (path: string) => fileURLToPath(new URL(`./src/${path}`, import.meta.url));
const distManifest = fileURLToPath(new URL("./dist/.vite/manifest.json", import.meta.url));

/**
 * Precache hanya shell aplikasi, chunk `/exam` dan `/login`, serta renderer soal (FE §12); chunk lain
 * di-cache saat dipakai (runtime). Daftar diambil dari manifest Vite yang sudah ditulis saat Workbox berjalan.
 */
type ManifestTransform = NonNullable<
  NonNullable<VitePWAOptions["workbox"]>["manifestTransforms"]
>[number];

const precacheShellExamLogin: ManifestTransform = (entries) => {
  const manifest = JSON.parse(readFileSync(distManifest, "utf8"));
  const keep = precacheFiles(manifest);
  const filtered = entries.filter(
    (entry) => !entry.url.startsWith("assets/") || keep.has(entry.url),
  );
  return { manifest: filtered, warnings: [] };
};

/**
 * TailAdmin, ApexCharts, docx, JSZip, TanStack Table, dan renderer soal (KaTeX) tidak boleh masuk
 * chunk yang langsung dimuat `/exam` atau `/login` (FE §4). Area dipecah lewat `React.lazy`; plugin ini menggagalkan build
 * bila pemecahan itu bocor. (`manualChunks` sudah usang di Vite 8, dan grup `codeSplitting`
 * menarik dependensinya, termasuk React, ke chunk grup.)
 */
function examChunkGuard(): Plugin {
  return {
    name: "ezcbt-exam-chunk-guard",
    apply: "build",
    generateBundle(_options, bundle) {
      const hits = forbiddenModules(bundle as never, [ROUTE_ENTRIES.exam, ROUTE_ENTRIES.login]);
      if (hits.length > 0) {
        this.error(`Modul terlarang di chunk /exam atau /login (FE §4):\n${hits.join("\n")}`);
      }
    },
  };
}

/**
 * Node menutup koneksi yang menganggur 6 detik (bawaan). WebKit Playwright di Windows gagal mengirim
 * `POST` yang berangkat tepat saat itu, sehingga tes E2E kadang gagal. Hanya server dev.
 */
function devKeepAlive(): Plugin {
  return {
    name: "ezcbt-dev-keep-alive",
    apply: "serve",
    configureServer({ httpServer }) {
      if (httpServer && "keepAliveTimeout" in httpServer) httpServer.keepAliveTimeout = 65_000;
    },
  };
}

/**
 * Server dev (`pnpm dev`, `pnpm e2e`): `/api` dan `/ws` diteruskan ke ezcbt-api (`make dev-api`)
 * dengan header `Host` tenant seed dev, karena tenant dikenali dari host (BE §5.2).
 */
const devApi = process.env.EZCBT_DEV_API_URL ?? "http://127.0.0.1:8080";
const devTenantHost = process.env.EZCBT_DEV_TENANT_HOST ?? "sekolah-a.goschool.id";

export default defineConfig({
  define: {
    __APP_VERSION__: JSON.stringify(pkg.version),
  },
  resolve: {
    alias: {
      "@/app": src("app"),
      "@/areas": src("areas"),
      "@/features": src("features"),
      "@/layouts": src("layouts"),
      "@/shared": src("shared"),
      "@/styles": src("styles"),
    },
  },
  plugins: [
    examChunkGuard(),
    devKeepAlive(),
    react(),
    tailwindcss(),
    VitePWA({
      registerType: "prompt",
      injectRegister: false,
      manifest: {
        name: "Ezyverse CBT",
        short_name: "Ezyverse CBT",
        lang: "id",
        display: "standalone",
        start_url: "/",
        background_color: "#ffffff",
        theme_color: "#465fff",
        icons: [{ src: "/favicon.svg", sizes: "any", type: "image/svg+xml" }],
      },
      workbox: {
        globPatterns: ["**/*.{js,css,html}", "assets/KaTeX_*.woff2"],
        manifestTransforms: [precacheShellExamLogin],
        navigateFallback: "/index.html",
        navigateFallbackDenylist: [/^\/api\//, /^\/ws/],
        // Respons API tidak di-cache (FE §12); hanya aset ber-hash dari host yang sama.
        runtimeCaching: [
          {
            urlPattern: ({ url, sameOrigin }) => sameOrigin && url.pathname.startsWith("/assets/"),
            handler: "CacheFirst",
            options: { cacheName: "ezcbt-assets", expiration: { maxEntries: 200 } },
          },
        ],
      },
    }),
  ],
  build: {
    manifest: true,
  },
  server: {
    proxy: {
      "/api": { target: devApi, headers: { host: devTenantHost } },
      "/ws": { target: devApi, ws: true, headers: { host: devTenantHost } },
    },
  },
  test: {
    environment: "jsdom",
    setupFiles: ["./src/test/setup.ts"],
    include: ["src/**/*.test.{ts,tsx}", "scripts/**/*.test.mjs"],
  },
});
