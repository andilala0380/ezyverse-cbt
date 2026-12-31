// `DeviceNoticeCard` (FE §16; PRD NTF-03, AUTH-07): kejadian perangkat dalam satu daftar, satu baris per
// siswa.
import { useTranslation } from "react-i18next";

import { cn } from "@/shared/lib/cn";
import { Button } from "@/shared/ui/button";
import { MonitoringLink, NOTICE_CARD, NoticeClose } from "@/shared/ui/notice-card";

export type DeviceNotice = {
  student: string;
  name: string;
  className: string;
  /** Tidak ada bila siswa sedang tidak mengerjakan ujian. */
  exam: string | null;
  kind: string;
  device: string | null;
  previous: string | null;
};

export function DeviceNoticeCard<T extends DeviceNotice>({
  notices,
  canMonitor,
  canEndSession,
  onClose,
  onCloseAll,
  onEndSession,
}: {
  /** Terbaru lebih dulu. */
  notices: readonly T[];
  canMonitor: boolean;
  canEndSession: boolean;
  onClose: (notice: T) => void;
  onCloseAll: () => void;
  onEndSession: (notice: T) => void;
}) {
  const { t } = useTranslation();
  if (notices.length === 0) return null;
  const title = t("notices.device.title", { total: notices.length });
  const devices = ({ device, previous }: DeviceNotice) => {
    if (device && previous) return t("notices.device.move", { from: previous, to: device });
    return device ? t("notices.device.enter", { to: device }) : null;
  };
  return (
    <div className={cn(NOTICE_CARD, "flex flex-col")}>
      <div className="flex items-center justify-between gap-2 border-b border-border py-1.5 pr-2 pl-3">
        <p className="font-medium">{title}</p>
        <Button variant="outline" size="sm" onClick={onCloseAll}>
          {t("notices.close_all")}
        </Button>
      </div>
      <ul
        aria-label={title}
        className="max-h-60 divide-y divide-border overflow-y-auto"
        // Daftar panjang digulir dengan keyboard.
        // eslint-disable-next-line jsx-a11y/no-noninteractive-tabindex
        tabIndex={0}
      >
        {notices.map((notice) => (
          <li key={notice.student} className="flex items-start gap-2 py-2 pr-2 pl-3">
            <div className="flex min-w-0 flex-1 flex-col gap-1">
              <p className="font-medium break-words">
                {notice.name} · {notice.className}
              </p>
              <p>{t(`notices.device.kind.${notice.kind}`)}</p>
              {devices(notice) ? (
                <p className="break-words text-muted-foreground">{devices(notice)}</p>
              ) : null}
              {notice.exam && canMonitor ? (
                <p>
                  <MonitoringLink exam={notice.exam} onOpen={() => onClose(notice)}>
                    {t("notices.open_monitoring")}
                  </MonitoringLink>
                </p>
              ) : null}
              {notice.kind === "account_in_use" && canEndSession ? (
                <Button
                  variant="outline"
                  size="sm"
                  className="self-start"
                  aria-label={t("notices.device.end_session_name", { name: notice.name })}
                  onClick={() => onEndSession(notice)}
                >
                  {t("notices.device.end_session")}
                </Button>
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
