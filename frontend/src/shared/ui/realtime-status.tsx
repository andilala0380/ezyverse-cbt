// Indikator *Realtime terputus* halaman staf (FE §10.4, PRD 7.4), dari hasil `useTopic`.
import { useTranslation } from "react-i18next";

import { Badge } from "./badge";
import { AlertIcon } from "./icons";

/** Wadah `status` selalu ada, agar pembaca layar mengumumkan perubahannya. */
export function RealtimeStatus({ disconnected }: { disconnected: boolean }) {
  const { t } = useTranslation();
  return (
    <span role="status">
      {disconnected && (
        <Badge variant="destructive">
          <AlertIcon data-icon="inline-start" aria-hidden />
          {t("common.realtime.disconnected")}
        </Badge>
      )}
    </span>
  );
}
