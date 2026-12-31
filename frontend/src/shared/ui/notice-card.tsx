// Kerangka kartu notifikasi staf (FE §16) dan tautan ke Live Monitoring ujian terkait.
import type { ReactNode } from "react";
import { Link } from "react-router";

import { cn } from "@/shared/lib/cn";
import { Button } from "@/shared/ui/button";
import { XIcon } from "@/shared/ui/icons";

/** Kartu di dalam wadah yang tembus klik (`pointer-events-none`). */
export const NOTICE_CARD =
  "pointer-events-auto rounded-xl border border-border bg-popover text-sm text-popover-foreground shadow-lg";

export function NoticeClose({ label, onClose }: { label: string; onClose: () => void }) {
  return (
    <Button
      variant="ghost"
      size="icon-sm"
      className="shrink-0"
      aria-label={label}
      onClick={onClose}
    >
      <XIcon aria-hidden="true" />
    </Button>
  );
}

export function MonitoringLink({
  exam,
  onOpen,
  className,
  children,
}: {
  exam: string;
  onOpen: () => void;
  className?: string;
  children: ReactNode;
}) {
  return (
    <Link
      to={`/admin/exams/${exam}/monitoring`}
      onClick={onOpen}
      className={cn("font-medium underline underline-offset-4", className)}
    >
      {children}
    </Link>
  );
}
