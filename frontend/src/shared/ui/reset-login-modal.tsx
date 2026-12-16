// `ResetLoginModal` (FE §8, §16; PRD AUTH-05): akun sedang aktif di perangkat lain
// (`account_in_use`); siswa dapat mengajukan reset login ke pengawas.
import { useTranslation } from "react-i18next";

import { Button } from "@/shared/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/shared/ui/dialog";

export function ResetLoginModal({
  open,
  message,
  pending,
  onRequestReset,
  onCancel,
}: {
  open: boolean;
  /** Pesan galat dari server. */
  message: string;
  pending: boolean;
  onRequestReset: () => void;
  onCancel: () => void;
}) {
  const { t } = useTranslation();
  return (
    <Dialog open={open} onOpenChange={(next) => !next && onCancel()}>
      <DialogContent>
        <DialogHeader>
          <DialogTitle>{t("auth.reset.title")}</DialogTitle>
          <DialogDescription>{message}</DialogDescription>
        </DialogHeader>
        <p className="text-sm text-muted-foreground">{t("auth.reset.hint")}</p>
        <DialogFooter>
          <Button variant="outline" onClick={onCancel}>
            {t("auth.reset.cancel")}
          </Button>
          <Button onClick={onRequestReset} disabled={pending}>
            {t("auth.reset.request")}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
