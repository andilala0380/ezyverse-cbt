import { useTranslation } from "react-i18next";

import { Button } from "@/shared/ui/button";

function StatusMessage({ messageKey, onRetry }: { messageKey: string; onRetry?: () => void }) {
  const { t } = useTranslation();
  return (
    <div className="flex min-h-[50svh] flex-col items-center justify-center gap-4 p-6 text-center">
      <p className="text-title-sm text-foreground">{t(messageKey)}</p>
      {onRetry ? <Button onClick={onRetry}>{t("common.actions.retry")}</Button> : null}
    </div>
  );
}

export function NotFoundPage() {
  return <StatusMessage messageKey="common.pages.not_found" />;
}

export function ForbiddenPage() {
  return <StatusMessage messageKey="common.pages.forbidden" />;
}

export function LoadFailedPage({ onRetry }: { onRetry: () => void }) {
  return <StatusMessage messageKey="common.pages.load_failed" onRetry={onRetry} />;
}

export function UnderConstruction({ titleKey }: { titleKey: string }) {
  const { t } = useTranslation();
  return (
    <section className="flex flex-col gap-2">
      <h1 className="text-title-lg font-semibold text-foreground">{t(titleKey)}</h1>
      <p className="text-muted-foreground">{t("common.pages.under_construction")}</p>
    </section>
  );
}
