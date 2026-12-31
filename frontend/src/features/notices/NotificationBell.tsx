// Lonceng di header staf sekolah (PRD NTF-02, NTF-05; ADR-0032). Membukanya menandai semuanya sudah
// dibaca; kejadian yang masuk sesudahnya tetap terhitung.
import { useEffect, useEffectEvent, useState, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";

import { ApiError, errorMessage } from "@/shared/lib/api-client";
import { useCan } from "@/shared/lib/authz";
import { formatDateTime } from "@/shared/lib/datetime";
import { Badge } from "@/shared/ui/badge";
import { Button } from "@/shared/ui/button";
import { BellIcon } from "@/shared/ui/icons";
import { Popover, PopoverContent, PopoverTitle, PopoverTrigger } from "@/shared/ui/popover";

import type { Notification } from "./api";
import { useNotifications } from "./queries";

/** Hitungan dari server berhenti di 100. */
const MAX_SHOWN = 99;

export function NotificationBell({ timeZone }: { timeZone?: string }) {
  const { t } = useTranslation();
  const [open, setOpen] = useState(false);
  const bell = useNotifications();
  const unread = bell.data?.pages[0]?.unread ?? 0;
  // Tanpa peran staf aktif, tidak ada lonceng (BE §11.3).
  if (bell.error instanceof ApiError && bell.error.status === 403) return null;
  const count =
    unread > MAX_SHOWN
      ? t("notices.bell.unread_many")
      : t("notices.bell.unread", { total: unread });
  return (
    <Popover open={open} onOpenChange={setOpen}>
      <PopoverTrigger
        render={
          <Button
            variant="outline"
            size="icon-lg"
            className="relative"
            aria-label={unread > 0 ? `${t("notices.bell.open")}, ${count}` : t("notices.bell.open")}
          />
        }
      >
        <BellIcon className="size-5" aria-hidden="true" />
        {unread > 0 ? (
          <span
            aria-hidden="true"
            className="absolute -top-2 -right-2 min-w-4 rounded-full bg-destructive px-1 text-center text-[0.625rem]/4 font-semibold text-white"
          >
            {unread > MAX_SHOWN ? `${MAX_SHOWN}+` : unread}
          </span>
        ) : null}
      </PopoverTrigger>
      <PopoverContent align="end" className="w-96 max-w-[calc(100vw-1.5rem)] gap-0 p-0">
        <PopoverTitle className="border-b border-border px-3 py-2.5">
          {t("notices.bell.title")}
        </PopoverTitle>
        {bell.data ? (
          <Entries bell={bell} timeZone={timeZone} onLeave={() => setOpen(false)} />
        ) : (
          <Notice>
            {bell.error ? (
              <>
                <p role="alert">
                  {t("notices.bell.load_failed", { message: errorMessage(bell.error) })}
                </p>
                <Button variant="outline" size="sm" onClick={() => void bell.refetch()}>
                  {t("common.actions.retry")}
                </Button>
              </>
            ) : (
              t("common.status.loading")
            )}
          </Notice>
        )}
      </PopoverContent>
    </Popover>
  );
}

function Notice({ children }: { children: ReactNode }) {
  return (
    <div className="flex flex-col items-start gap-2 px-3 py-4 text-muted-foreground">
      {children}
    </div>
  );
}

function Entries({
  bell,
  timeZone,
  onLeave,
}: {
  bell: ReturnType<typeof useNotifications>;
  timeZone?: string;
  onLeave: () => void;
}) {
  const { t } = useTranslation();
  const canMonitor = useCan("exams:monitor");
  const items = bell.data?.pages.flatMap((page) => page.items) ?? [];
  // Yang belum dibaca saat panel dibuka tetap bertanda selama panelnya terbuka.
  const [opened] = useState({ newest: items[0]?.id, unread: bell.data?.pages[0]?.unread ?? 0 });
  const markOpened = useEffectEvent(() => {
    if (opened.newest && opened.unread > 0) bell.markRead(opened.newest);
  });
  useEffect(() => markOpened(), []);

  if (items.length === 0) return <Notice>{t("notices.bell.empty")}</Notice>;
  const start = items.findIndex((item) => item.id === opened.newest);
  const isNew = (item: Notification, index: number) =>
    !item.read || (index >= start && index < start + opened.unread);
  return (
    <div
      className="max-h-[min(28rem,70dvh)] overflow-y-auto"
      role="region"
      aria-label={t("notices.bell.title")}
      // Daftar panjang digulir dengan keyboard.
      // eslint-disable-next-line jsx-a11y/no-noninteractive-tabindex
      tabIndex={0}
    >
      <ul className="divide-y divide-border">
        {items.map((item, index) => (
          <li key={item.id}>
            <Entry
              item={item}
              isNew={isNew(item, index)}
              timeZone={timeZone}
              href={
                canMonitor && item.exam_id ? `/admin/exams/${item.exam_id}/monitoring` : undefined
              }
              onLeave={onLeave}
            />
          </li>
        ))}
      </ul>
      {bell.hasNextPage ? (
        <div className="border-t border-border p-2">
          <Button
            variant="ghost"
            className="w-full"
            disabled={bell.isFetchingNextPage}
            onClick={() => void bell.fetchNextPage()}
          >
            {t("notices.bell.more")}
          </Button>
          {bell.isFetchNextPageError ? (
            <p role="alert" className="px-2 pt-1 text-destructive">
              {t("notices.bell.load_failed", { message: errorMessage(bell.error) })}
            </p>
          ) : null}
        </div>
      ) : null}
    </div>
  );
}

function Entry({
  item,
  isNew,
  timeZone,
  href,
  onLeave,
}: {
  item: Notification;
  isNew: boolean;
  timeZone?: string;
  href?: string;
  onLeave: () => void;
}) {
  const { t, i18n } = useTranslation();
  const who = [item.student_name, item.class_name].filter(Boolean).join(" · ");
  const body = (
    <>
      <span className="flex items-start justify-between gap-2">
        <span className="font-medium break-words">{who || t("notices.system.title")}</span>
        {isNew ? <Badge className="shrink-0">{t("notices.bell.new")}</Badge> : null}
      </span>
      <What item={item} />
      <span className="text-muted-foreground">
        {[item.exam_title, formatDateTime(item.created_at, timeZone, i18n.language)]
          .filter(Boolean)
          .join(" · ")}
      </span>
    </>
  );
  const layout = "flex flex-col gap-0.5 px-3 py-2.5";
  if (!href) return <div className={layout}>{body}</div>;
  return (
    <Link
      to={href}
      onClick={onLeave}
      className={`${layout} outline-none hover:bg-muted focus-visible:ring-3 focus-visible:ring-ring/50 focus-visible:ring-inset`}
    >
      {body}
    </Link>
  );
}

function What({ item }: { item: Notification }) {
  const { t } = useTranslation();
  switch (item.kind) {
    case "violation": {
      const { type, strikes, strike_limit: limit, blocked } = item.data;
      return (
        <>
          <span>
            {t(`notices.violation.type.${type}`)} ·{" "}
            {t("notices.violation.count", { strike: strikes, limit })}
          </span>
          {blocked ? (
            <span className="font-medium text-destructive">{t("notices.violation.blocked")}</span>
          ) : null}
        </>
      );
    }
    case "device_event":
      return <span>{t(`notices.device.kind.${item.data.kind}`)}</span>;
    case "system_notice":
      return <span>{t("notices.system.auto_submit", { total: item.data.count })}</span>;
  }
}
