import { afterEach } from "vitest";

// Berkas uji `// @vitest-environment node` (scripts/) tidak punya DOM.
if (typeof window !== "undefined") {
  (globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
  const { cleanup } = await import("@testing-library/react");
  afterEach(() => {
    cleanup();
    localStorage.clear();
  });
}
