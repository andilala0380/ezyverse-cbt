// Dialog penjelasan saat sesi diakhiri server (`force_logout`/`kick`, FE §8). Menutup dialog dengan
// cara apa pun berarti lanjut ke `/login`.
import { useTranslation } from "react-i18next";

import type { EndedReason } from "@/shared/lib/session";
import { Button } from "@/shared/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/shared/ui/dialog";

export function SessionEndedDialog({
  reason,
  onConfirm,
}: {
  reason: EndedReason;
  onConfirm: () => void;
}) {
  const { t } = useTranslation();
  return (
    <Dialog open onOpenChange={(open) => !open && onConfirm()}>
      <DialogContent showCloseButton={false} role="alertdialog">
        <DialogHeader>
          <DialogTitle>{t("auth.ended.title")}</DialogTitle>
          <DialogDescription>
            {reason === "kick" ? t("auth.ended.kick") : t("auth.ended.force_logout")}
          </DialogDescription>
        </DialogHeader>
        <DialogFooter>
          <Button onClick={onConfirm}>{t("auth.ended.confirm")}</Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
