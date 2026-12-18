// `/impersonate` di host tenant (PLT-04, Q-107 a): menerima access token impersonasi dari tab
// konsol yang membukanya, memuat pengguna lewat `GET /auth/me`, lalu masuk ke `/admin`. Dibuka
// tanpa konsol, dimuat ulang, atau setelah sesi berakhir: hanya pesan untuk menutup tab.
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { useNavigate } from "react-router";

import { api } from "@/shared/lib/api-client";
import { receiveImpersonation } from "@/shared/lib/impersonation";
import { useSession } from "@/shared/lib/session";

type Phase = "waiting" | "failed" | "none";

export default function ImpersonatePage({ consoleHost }: { consoleHost: string | null }) {
  const { t } = useTranslation();
  const navigate = useNavigate();
  const [phase, setPhase] = useState<Phase>(() =>
    consoleHost && window.opener ? "waiting" : "none",
  );

  useEffect(() => {
    if (!consoleHost || phase !== "waiting") return;
    return receiveImpersonation(consoleHost, (token) => {
      const session = useSession.getState();
      session.startImpersonation(token.access_token);
      void api
        .GET("/api/v1/auth/me")
        .then(({ data }) => {
          if (!data) throw new Error("respons /auth/me kosong");
          useSession.getState().setUser(data.user);
          void navigate("/admin", { replace: true });
        })
        .catch(() => {
          useSession.getState().clear();
          setPhase("failed");
        });
    });
  }, [consoleHost, phase, navigate]);

  const message = {
    waiting: t("auth.impersonation.waiting"),
    failed: t("auth.impersonation.failed"),
    none: t("auth.impersonation.none"),
  }[phase];
  return (
    <main className="flex min-h-svh flex-col items-center justify-center gap-4 p-6 text-center">
      <h1 className="text-title-sm font-semibold text-foreground">
        {t("auth.impersonation.title")}
      </h1>
      <p role="status" className="text-muted-foreground">
        {message}
      </p>
    </main>
  );
}
