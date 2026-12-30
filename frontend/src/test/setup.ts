import { afterEach } from "vitest";

// Berkas uji `// @vitest-environment node` (scripts/) tidak punya DOM.
if (typeof window !== "undefined") {
  (globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
  const { cleanup } = await import("@testing-library/react");
  // Di aplikasi dimuat oleh area staf, yang tidak ikut dirender di tes halaman.
  await import("@/shared/i18n/staff");
  afterEach(() => {
    cleanup();
    localStorage.clear();
  });
}
