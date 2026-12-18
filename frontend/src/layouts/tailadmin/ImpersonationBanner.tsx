// Banner impersonasi (PLT-04, Q-105): tampil selama sesi impersonasi dengan sisa waktunya. Saat
// `ends_at` tercapai, sesi diakhiri di klien tanpa menunggu 401 dari server.
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";

import { useLoadedMe } from "@/shared/lib/me";
import { useSession } from "@/shared/lib/session";

const MINUTE_MS = 60_000;

export function ImpersonationBanner() {
  const { t } = useTranslation();
  const endsAt = useLoadedMe()?.impersonation?.ends_at;
  const [now, setNow] = useState(() => Date.now());

  const end = endsAt ? Date.parse(endsAt) : Number.NaN;
  useEffect(() => {
    if (Number.isNaN(end)) return;
    const timer = window.setInterval(() => setNow(Date.now()), 1000);
    return () => window.clearInterval(timer);
  }, [end]);

  const left = end - now;
  useEffect(() => {
    if (left <= 0) useSession.getState().end("impersonation_ended");
  }, [left]);

  if (Number.isNaN(end)) return null;
  return (
    <div
      role="status"
      className="border-b border-warning/40 bg-warning/15 px-4 py-2 text-sm font-medium text-foreground"
    >
      {t("common.impersonation.banner", {
        endsAt: new Date(end),
        minutes: Math.max(0, Math.ceil(left / MINUTE_MS)),
      })}
    </div>
  );
}
