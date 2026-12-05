import { useTranslation } from "react-i18next";

export function Loading() {
  const { t } = useTranslation();
  return (
    <div role="status" className="flex min-h-svh items-center justify-center text-muted-foreground">
      {t("common.status.loading")}
    </div>
  );
}
