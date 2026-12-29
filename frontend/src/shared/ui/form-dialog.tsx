// Dialog berisi form (FE §17): tombol simpan/batal, galat umum dari server, dan peringatan sebelum
// menutup dialog yang perubahannya belum disimpan.
import { useState, type FormEvent, type ReactNode } from "react";
import { useTranslation } from "react-i18next";

import { Button } from "@/shared/ui/button";
import { ConfirmDialog } from "@/shared/ui/confirm-dialog";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/shared/ui/dialog";

export function FormDialog({
  open,
  title,
  description,
  submitLabel,
  submitDisabled = false,
  dirty,
  pending,
  error,
  onSubmit,
  onClose,
  children,
}: {
  open: boolean;
  title: string;
  description?: string;
  submitLabel: string;
  /** Isi form belum siap, misalnya datanya masih dimuat. */
  submitDisabled?: boolean;
  /** Ada perubahan yang belum disimpan. */
  dirty: boolean;
  pending: boolean;
  /** Pesan galat umum dari server. */
  error: string | null;
  onSubmit: (event: FormEvent<HTMLFormElement>) => void;
  onClose: () => void;
  children: ReactNode;
}) {
  const { t } = useTranslation();
  const [confirmDiscard, setConfirmDiscard] = useState(false);

  const requestClose = () => {
    if (pending) return;
    if (dirty) setConfirmDiscard(true);
    else onClose();
  };

  return (
    <>
      <Dialog open={open} onOpenChange={(next) => !next && requestClose()}>
        <DialogContent className="sm:max-w-lg">
          <form onSubmit={onSubmit} noValidate className="flex flex-col gap-4">
            <DialogHeader>
              <DialogTitle className="pr-6">{title}</DialogTitle>
              {description ? <DialogDescription>{description}</DialogDescription> : null}
            </DialogHeader>
            {children}
            {error ? (
              <p role="alert" className="text-sm text-destructive">
                {error}
              </p>
            ) : null}
            <DialogFooter>
              <Button type="button" variant="outline" onClick={requestClose} disabled={pending}>
                {t("common.actions.cancel")}
              </Button>
              <Button type="submit" disabled={pending || submitDisabled}>
                {submitLabel}
              </Button>
            </DialogFooter>
          </form>
        </DialogContent>
      </Dialog>
      <ConfirmDialog
        open={confirmDiscard}
        title={t("common.discard.title")}
        description={t("common.discard.description")}
        confirmLabel={t("common.discard.confirm")}
        destructive
        onConfirm={() => {
          setConfirmDiscard(false);
          onClose();
        }}
        onCancel={() => setConfirmDiscard(false)}
      />
    </>
  );
}
