// Pratinjau mengambang (PRD QB-04; Q-154 opsi a): panel di sisi kanan yang tidak menutup editor;
// di layar sempit menjadi dialog.
import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";

import { useIsMobile } from "@/shared/lib/use-mobile";
import { Button } from "@/shared/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from "@/shared/ui/dialog";
import { XIcon } from "@/shared/ui/icons";

export function PreviewPanel({
  id,
  onClose,
  children,
}: {
  id: string;
  onClose: () => void;
  children: ReactNode;
}) {
  const { t } = useTranslation();
  const narrow = useIsMobile();
  if (narrow) {
    return (
      <Dialog open onOpenChange={(next) => !next && onClose()}>
        <DialogContent id={id} className="sm:max-w-2xl">
          <DialogHeader>
            <DialogTitle>{t("question_bank.preview.title")}</DialogTitle>
            <DialogDescription>{t("question_bank.preview.description")}</DialogDescription>
          </DialogHeader>
          {children}
        </DialogContent>
      </Dialog>
    );
  }
  return (
    <aside
      id={id}
      aria-label={t("question_bank.preview.title")}
      className="fixed right-6 bottom-6 z-40 flex max-h-[calc(100dvh-8rem)] w-104 flex-col rounded-xl border border-border bg-card shadow-lg"
    >
      <div className="flex items-center justify-between gap-2 border-b border-border px-4 py-2">
        <h2 className="text-sm font-semibold text-foreground">
          {t("question_bank.preview.title")}
        </h2>
        <Button variant="ghost" size="icon-sm" onClick={onClose}>
          <XIcon aria-hidden="true" />
          <span className="sr-only">{t("question_bank.preview.close")}</span>
        </Button>
      </div>
      {/* Dapat digulir dengan papan ketik (axe `scrollable-region-focusable`). */}
      <div
        role="region"
        aria-label={t("question_bank.preview.content")}
        // eslint-disable-next-line jsx-a11y/no-noninteractive-tabindex
        tabIndex={0}
        className="overflow-y-auto p-4 outline-none focus-visible:ring-3 focus-visible:ring-ring/50"
      >
        {children}
      </div>
    </aside>
  );
}
