// Pengaturan sekolah (PRD SET-02; Q-172): dilihat dengan `settings:view`, bagian Keamanan diubah
// dengan `settings:security`. Pengaturan lain menyusul di F3-08.
import { useId } from "react";
import { useTranslation } from "react-i18next";

import { Loading } from "@/app/guards/Loading";
import { errorMessage } from "@/shared/lib/api-client";
import { useCan } from "@/shared/lib/authz";
import { Button } from "@/shared/ui/button";

import { AutoSubmitCard } from "../components/AutoSubmitCard";
import { useSettings } from "../queries";

export default function SettingsPage() {
  const { t } = useTranslation();
  const settings = useSettings();
  const canChange = useCan("settings:security");
  const securityId = useId();

  return (
    <section className="flex flex-col gap-4">
      <h1 className="text-title-lg font-semibold text-foreground">{t("settings.title")}</h1>
      {settings.isPending ? <Loading /> : null}
      {settings.isError ? (
        <div role="alert" className="flex flex-col items-start gap-2 text-sm">
          <p className="text-destructive">{errorMessage(settings.error)}</p>
          <Button variant="outline" size="sm" onClick={() => void settings.refetch()}>
            {t("common.actions.retry")}
          </Button>
        </div>
      ) : null}
      {settings.data ? (
        <section aria-labelledby={securityId} className="flex flex-col gap-3">
          <h2 id={securityId} className="text-base font-semibold text-foreground">
            {t("settings.security.title")}
          </h2>
          {canChange ? null : (
            <p className="text-sm text-muted-foreground">{t("settings.security.read_only")}</p>
          )}
          <div className="grid gap-4 sm:grid-cols-2 xl:grid-cols-3">
            <AutoSubmitCard enabled={settings.data.auto_submit_expired} />
          </div>
        </section>
      ) : null}
    </section>
  );
}
