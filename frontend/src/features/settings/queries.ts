// Kunci query dan hook pengaturan sekolah (FE §7.3).
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { getAutoSubmitPreview, getSettings, updateSettings } from "./api";

export const settingsKeys = {
  all: ["settings"] as const,
  autoSubmitPreview: ["settings", "auto-submit-preview"] as const,
};

export function useSettings() {
  return useQuery({ queryKey: settingsKeys.all, queryFn: getSettings });
}

/** Selalu dihitung ulang saat dipasang: jumlahnya berubah selama ada ujian yang berjalan. */
export function useAutoSubmitPreview() {
  return useQuery({
    queryKey: settingsKeys.autoSubmitPreview,
    queryFn: getAutoSubmitPreview,
    staleTime: 0,
    gcTime: 0,
  });
}

export function useUpdateSettings() {
  const client = useQueryClient();
  return useMutation({
    mutationFn: updateSettings,
    onSuccess: (saved) => client.setQueryData(settingsKeys.all, saved),
  });
}
