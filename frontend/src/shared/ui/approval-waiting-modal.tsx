// `ApprovalWaitingModal` (FE §8, §16; PRD AUTH-06): menunggu izin pengawas dengan penghitung waktu
// tunggu. Hanya tertutup lewat *Batalkan*: klik di luar dan `Esc` diabaikan.
import { useEffect, useState } from "react";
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

/** Lama menunggu dalam format `mm:ss` (jam ditambahkan bila lebih dari satu jam). */
export function formatElapsed(ms: number): string {
  const total = Math.max(0, Math.floor(ms / 1000));
  const pad = (n: number) => String(n).padStart(2, "0");
  const hours = Math.floor(total / 3600);
  const rest = `${pad(Math.floor((total % 3600) / 60))}:${pad(total % 60)}`;
  return hours > 0 ? `${hours}:${rest}` : rest;
}

function Elapsed({ since }: { since: number }) {
  const { t } = useTranslation();
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    const id = setInterval(() => setNow(Date.now()), 1000);
    return () => clearInterval(id);
  }, []);
  return (
    <p className="text-sm">
      {t("auth.waiting.elapsed")}{" "}
      <span role="timer" className="font-medium tabular-nums">
        {formatElapsed(now - since)}
      </span>
    </p>
  );
}

export function ApprovalWaitingModal({
  open,
  message,
  since,
  onCancel,
}: {
  open: boolean;
  /** Pesan galat dari server (`device_approval_pending` / `login_reset_pending`). */
  message: string;
  /** `Date.now()` saat mulai menunggu. */
  since: number;
  onCancel: () => void;
}) {
  const { t } = useTranslation();
  return (
    <Dialog open={open} disablePointerDismissal>
      <DialogContent showCloseButton={false}>
        <DialogHeader>
          <DialogTitle>{t("auth.waiting.title")}</DialogTitle>
          <DialogDescription>{message}</DialogDescription>
        </DialogHeader>
        <p className="text-sm text-muted-foreground">{t("auth.waiting.hint")}</p>
        <Elapsed since={since} />
        <DialogFooter>
          <Button variant="outline" onClick={onCancel}>
            {t("auth.waiting.cancel")}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
