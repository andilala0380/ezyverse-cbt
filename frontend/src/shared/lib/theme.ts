// Tema terang/gelap lewat kelas `dark` pada `<html>` (FE §6). Preferensi disimpan di perangkat.
import { create } from "zustand";

export type ThemeMode = "light" | "dark";
export const THEME_KEY = "ezcbt_theme";

function initialMode(): ThemeMode {
  const saved = localStorage.getItem(THEME_KEY);
  if (saved === "light" || saved === "dark") return saved;
  return window.matchMedia?.("(prefers-color-scheme: dark)").matches ? "dark" : "light";
}

export function applyThemeMode(mode: ThemeMode, root: HTMLElement = document.documentElement) {
  root.classList.toggle("dark", mode === "dark");
  root.style.colorScheme = mode;
}

type ThemeState = { mode: ThemeMode; toggle: () => void };

export const useTheme = create<ThemeState>()((set, get) => ({
  mode: initialMode(),
  toggle: () => {
    const mode: ThemeMode = get().mode === "dark" ? "light" : "dark";
    localStorage.setItem(THEME_KEY, mode);
    applyThemeMode(mode);
    set({ mode });
  },
}));
