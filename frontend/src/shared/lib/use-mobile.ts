// Diadaptasi dari `hooks/use-mobile.ts` TailAdmin React 2.5.1 (MIT, lihat
// layouts/tailadmin/LICENSE.md); memakai `useSyncExternalStore` alih-alih state di efek.
import { useSyncExternalStore } from "react";

const MOBILE_BREAKPOINT = 1280; // xl, sama dengan sidebar TailAdmin (`xl:translate-x-0`)
const QUERY = `(max-width: ${MOBILE_BREAKPOINT - 1}px)`;

function subscribe(onChange: () => void) {
  const mql = window.matchMedia(QUERY);
  mql.addEventListener("change", onChange);
  return () => mql.removeEventListener("change", onChange);
}

export function useIsMobile(): boolean {
  return useSyncExternalStore(
    subscribe,
    () => window.matchMedia(QUERY).matches,
    () => false,
  );
}
