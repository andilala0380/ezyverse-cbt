// Diadaptasi dari `hooks/use-mobile.ts` TailAdmin React 2.5.1 (MIT, lihat
// layouts/tailadmin/LICENSE.md); memakai `useSyncExternalStore` alih-alih state di efek.
import { useCallback, useSyncExternalStore } from "react";

const MOBILE_BREAKPOINT = 1280; // xl, sama dengan sidebar TailAdmin (`xl:translate-x-0`)

export function useMediaQuery(query: string): boolean {
  const subscribe = useCallback(
    (onChange: () => void) => {
      const mql = window.matchMedia(query);
      mql.addEventListener("change", onChange);
      return () => mql.removeEventListener("change", onChange);
    },
    [query],
  );
  return useSyncExternalStore(
    subscribe,
    () => window.matchMedia(query).matches,
    () => false,
  );
}

export function useIsMobile(): boolean {
  return useMediaQuery(`(max-width: ${MOBILE_BREAKPOINT - 1}px)`);
}
