// Penggabung kelas Tailwind. Diadaptasi dari `utils/cn.ts` TailAdmin React 2.5.1 (MIT): utilitas
// kustom TailAdmin (`text-title-*`, `shadow-theme-*`, `menu-item-*`) dikenali tailwind-merge agar
// tidak saling menghapus dengan kelas bawaan.
import { type ClassValue, clsx } from "clsx";
import { extendTailwindMerge } from "tailwind-merge";

type CustomClassGroups = "menu-item-state" | "menu-item-icon-state";

const twMerge = extendTailwindMerge<CustomClassGroups>({
  extend: {
    classGroups: {
      "font-size": ["text-title-sm", "text-title-lg"],
      shadow: ["shadow-theme-xs", "shadow-theme-sm", "shadow-theme-md", "shadow-theme-lg"],
      "menu-item-state": ["menu-item-active", "menu-item-inactive"],
      "menu-item-icon-state": ["menu-item-icon-active", "menu-item-icon-inactive"],
    },
  },
});

export function cn(...inputs: ClassValue[]) {
  return twMerge(clsx(inputs));
}
