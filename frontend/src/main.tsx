import "@/styles/tokens.css";

import { StrictMode } from "react";
import { createRoot } from "react-dom/client";

import { App } from "@/app/App";
import { createQueryClient, Providers } from "@/app/providers";
import { applyThemeMode, useTheme } from "@/shared/lib/theme";

applyThemeMode(useTheme.getState().mode);

const root = document.getElementById("root");
if (root) {
  createRoot(root).render(
    <StrictMode>
      <Providers client={createQueryClient()}>
        <App />
      </Providers>
    </StrictMode>,
  );
}
