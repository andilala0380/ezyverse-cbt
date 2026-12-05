// Service Worker dengan `registerType: 'prompt'` (FE §12). Halaman staf menampilkan toast
// *Versi baru tersedia — Muat ulang*. Halaman ujian tidak menampilkan apa pun: pembaruan diterapkan
// saat aplikasi dimuat ulang (penundaan sampai tidak ada ujian aktif di Dexie menyusul di F1).
import { useEffect } from "react";
import { useTranslation } from "react-i18next";
import { useLocation } from "react-router";
import { useRegisterSW } from "virtual:pwa-register/react";

import { toast } from "@/shared/ui/toast";

export function PwaUpdatePrompt() {
  const { t } = useTranslation();
  const { pathname } = useLocation();
  const {
    needRefresh: [needRefresh],
    updateServiceWorker,
  } = useRegisterSW();
  const inExam = pathname === "/exam" || pathname.startsWith("/exam/");

  useEffect(() => {
    if (!needRefresh || inExam) return;
    const id = toast.add({
      title: t("common.pwa.update_available"),
      timeout: 0,
      actionProps: {
        children: t("common.actions.reload"),
        onClick: () => void updateServiceWorker(true),
      },
    });
    return () => toast.close(id);
  }, [needRefresh, inExam, t, updateServiceWorker]);

  return null;
}
