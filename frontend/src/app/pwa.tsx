// Service Worker dengan `registerType: 'prompt'` (FE §12). Halaman staf menampilkan toast
// *Versi baru tersedia — Muat ulang*. Halaman ujian tidak menampilkan apa pun: pembaruan diterapkan
// saat siswa berada di daftar ujian dan tidak ada ujian yang dikerjakan di perangkat ini.
import { useEffect } from "react";
import { useTranslation } from "react-i18next";
import { useLocation } from "react-router";
import { useRegisterSW } from "virtual:pwa-register/react";

import { hasLocalExam } from "@/shared/lib/offline";
import { useSession } from "@/shared/lib/session";
import { toast } from "@/shared/ui/toast";

export function PwaUpdatePrompt() {
  const { t } = useTranslation();
  const { pathname } = useLocation();
  const {
    needRefresh: [needRefresh],
    updateServiceWorker,
  } = useRegisterSW();
  const inList = pathname === "/exam";
  const inExam = inList || pathname.startsWith("/exam/");
  const signedIn = useSession((s) => s.user !== null);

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

  useEffect(() => {
    if (!needRefresh || !inList || !signedIn) return;
    let open = true;
    void hasLocalExam().then((active) => {
      if (open && !active) void updateServiceWorker(true);
    });
    return () => {
      open = false;
    };
  }, [needRefresh, inList, signedIn, updateServiceWorker]);

  return null;
}
