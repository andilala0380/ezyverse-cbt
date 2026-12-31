// `SystemNoticeCard` (FE §16; PRD NTF-04): kartu *Tindakan Sistem* sebuah ujian.
import { useTranslation } from "react-i18next";

import { cn } from "@/shared/lib/cn";
import { MonitoringLink, NOTICE_CARD, NoticeClose } from "@/shared/ui/notice-card";

export type SystemNotice = { exam: string; title: string; count: number };

export function SystemNoticeCard({
  notice,
  canMonitor,
  onClose,
}: {
  notice: SystemNotice;
  canMonitor: boolean;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  return (
    <div className={cn(NOTICE_CARD, "flex items-start gap-2 py-2.5 pr-2 pl-3")}>
      <div className="flex min-w-0 flex-1 flex-col gap-0.5">
        <p className="font-medium">{t("notices.system.title")}</p>
        <p>{t("notices.system.auto_submit", { total: notice.count })}</p>
        <p className="truncate text-muted-foreground">{notice.title}</p>
        {canMonitor ? (
          <p>
            <MonitoringLink exam={notice.exam} onOpen={onClose}>
              {t("notices.open_monitoring")}
            </MonitoringLink>
          </p>
        ) : null}
      </div>
      <NoticeClose label={t("notices.close_name", { name: notice.title })} onClose={onClose} />
    </div>
  );
}
