// `ViolationToastStack` (FE §16; PRD NTF-01, NTF-02): satu kartu per siswa per ujian, yang diblokir
// didahulukan, sisanya dihitung.
import { useTranslation } from "react-i18next";

import { cn } from "@/shared/lib/cn";
import { Button } from "@/shared/ui/button";
import { MonitoringLink, NOTICE_CARD, NoticeClose } from "@/shared/ui/notice-card";

export type ViolationNotice = {
  exam: string;
  student: string;
  name: string;
  className: string;
  examTitle: string;
  kind: string;
  strikes: number;
  limit: number;
  /** Pelanggaran ini memblokir siswa: kartunya bertahan sampai ditutup. */
  blocked: boolean;
};

export function ViolationToastStack<T extends ViolationNotice>({
  notices,
  max,
  canMonitor,
  onClose,
  onCloseAll,
}: {
  /** Terbaru lebih dulu. */
  notices: readonly T[];
  max: number;
  canMonitor: boolean;
  onClose: (notice: T) => void;
  onCloseAll: () => void;
}) {
  const { t } = useTranslation();
  if (notices.length === 0) return null;
  const shown = [...notices].sort((a, b) => Number(b.blocked) - Number(a.blocked)).slice(0, max);
  const hidden = notices.length - shown.length;
  return (
    <div className="flex flex-col gap-2">
      {notices.length > 1 ? (
        <div className={cn(NOTICE_CARD, "flex items-center justify-between gap-2 px-3 py-1.5")}>
          <span className="text-muted-foreground">
            {hidden > 0
              ? t("notices.violation.more", { total: hidden })
              : t("notices.violation.total", { total: notices.length })}
          </span>
          <Button variant="outline" size="sm" onClick={onCloseAll}>
            {t("notices.close_all")}
          </Button>
        </div>
      ) : null}
      <ul aria-label={t("notices.violation.title")} className="flex flex-col gap-2">
        {shown.map((notice) => (
          <li
            key={`${notice.exam}:${notice.student}`}
            className={cn(
              NOTICE_CARD,
              "flex items-start gap-2 py-2.5 pr-2 pl-3",
              notice.blocked && "border-2 border-destructive",
            )}
          >
            <div className="flex min-w-0 flex-1 flex-col gap-0.5">
              <p className="font-medium break-words">
                {notice.name} · {notice.className}
              </p>
              <p>
                {t(`notices.violation.type.${notice.kind}`)} ·{" "}
                {t("notices.violation.count", { strike: notice.strikes, limit: notice.limit })}
              </p>
              <p className="truncate text-muted-foreground">{notice.examTitle}</p>
              {notice.blocked ? (
                <p className="font-medium text-destructive">
                  {t("notices.violation.blocked")}{" "}
                  {canMonitor ? (
                    <MonitoringLink exam={notice.exam} onOpen={() => onClose(notice)}>
                      {t("notices.violation.unblock")}
                    </MonitoringLink>
                  ) : null}
                </p>
              ) : null}
            </div>
            <NoticeClose
              label={t("notices.close_name", { name: notice.name })}
              onClose={() => onClose(notice)}
            />
          </li>
        ))}
      </ul>
    </div>
  );
}
