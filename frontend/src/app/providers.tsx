// Provider global (FE §3): QueryClient, i18n, tema, toast.
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import type { ReactNode } from "react";
import { I18nextProvider } from "react-i18next";

import { i18n } from "@/shared/i18n";
import { Toaster } from "@/shared/ui/toast";
import { TooltipProvider } from "@/shared/ui/tooltip-provider";

export function createQueryClient() {
  // `staleTime` bawaan 30 detik untuk data master (FE §7.2).
  return new QueryClient({ defaultOptions: { queries: { staleTime: 30_000 } } });
}

export function Providers({ client, children }: { client: QueryClient; children: ReactNode }) {
  return (
    <QueryClientProvider client={client}>
      <I18nextProvider i18n={i18n}>
        <TooltipProvider>
          <Toaster>{children}</Toaster>
        </TooltipProvider>
      </I18nextProvider>
    </QueryClientProvider>
  );
}
