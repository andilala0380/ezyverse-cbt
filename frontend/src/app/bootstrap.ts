// `GET /api/v1/bootstrap` (FE §4): jenis host dan profil tenant sebelum router dibentuk.
import { useQuery } from "@tanstack/react-query";
import { useEffect } from "react";

import { setLanguage } from "@/shared/i18n";
import { api } from "@/shared/lib/api-client";
import { applyTenantAccent } from "@/shared/lib/tenant-theme";
import type { components } from "@/shared/types/api";

export type Bootstrap = components["schemas"]["BootstrapResponse"];

export function useBootstrap() {
  const query = useQuery({
    queryKey: ["app", "bootstrap"],
    queryFn: async () => (await api.GET("/api/v1/bootstrap")).data as Bootstrap,
    staleTime: Infinity,
    retry: 2,
  });
  const tenant = query.data?.tenant;
  useEffect(() => {
    setLanguage(tenant?.default_language);
    applyTenantAccent(tenant?.accent_color);
    if (tenant?.name) document.title = tenant.name;
  }, [tenant]);
  return query;
}
