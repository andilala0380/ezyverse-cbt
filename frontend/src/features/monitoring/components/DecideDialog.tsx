// Konfirmasi keputusan permintaan perangkat (PRD PRC-09; Q-158): menyetujui yang terpilih, atau menolak
// satu maupun banyak dengan alasan opsional untuk siswa.
import { useRef, useState } from "react";
import { useForm } from "react-hook-form";
import { useTranslation } from "react-i18next";

import { errorMessage } from "@/shared/lib/api-client";
import { BATCH_MAX } from "@/shared/lib/bulk";
import { zodResolver } from "@/shared/lib/form";
import { BulkResultView } from "@/shared/ui/bulk-action-dialog";
import { Dialog, DialogContent } from "@/shared/ui/dialog";
import { FormDialog } from "@/shared/ui/form-dialog";
import { describedBy, FormField } from "@/shared/ui/form-field";
import { Input } from "@/shared/ui/input";
import { toast } from "@/shared/ui/toast";

import { REASON_MAX } from "../actions";
import { decideDevices, type DeviceRequest, type Outcome } from "../api";
import { rejectSchema } from "../devices";
import { useKeyOf, useSubmit } from "../submit";

const REASON_ID = "device-reason";

export default function DecideDialog({
  exam,
  approve,
  requests,
  left,
  onSettled,
  onClose,
}: {
  exam: string;
  approve: boolean;
  requests: readonly DeviceRequest[];
  left: number;
  /** ID yang sudah dijawab server, diputuskan maupun dilewati. */
  onSettled: (ids: readonly string[]) => void;
  /** `decided` `false` bila dibatalkan. */
  onClose: (decided: boolean) => void;
}) {
  const { t } = useTranslation();
  const action = approve ? "approve" : "reject";
  const keyOf = useKeyOf();
  const queue = useRef(requests.map((row) => row.id));
  const outcome = useRef<Outcome>({ processed: [], skipped: [] });
  const [result, setResult] = useState<Outcome | null>(null);
  const form = useForm({ resolver: zodResolver(rejectSchema), defaultValues: { reason: "" } });
  const { errors } = form.formState;
  const reasonField = form.register("reason");
  const summary = (total: number) => t(`monitoring.devices.${action}_done`, { total });

  const submit = useSubmit(
    form,
    ["reason"],
    async ({ reason }) => {
      // Dimulai lagi dari potongan yang gagal, dengan kunci yang sama.
      while (queue.current.length > 0) {
        const ids = queue.current.slice(0, BATCH_MAX);
        const body = { request_ids: ids, approve, reason: reason || null };
        const { processed, skipped } = await decideDevices(exam, body, keyOf(body));
        outcome.current = {
          processed: [...outcome.current.processed, ...processed],
          skipped: [...outcome.current.skipped, ...skipped],
        };
        queue.current = queue.current.slice(ids.length);
        onSettled(ids);
      }
      const { processed, skipped } = outcome.current;
      if (skipped.length > 0) {
        setResult(outcome.current);
        return;
      }
      toast.add({ title: summary(processed.length), type: "success" });
      onClose(true);
    },
    errorMessage,
  );

  if (result) {
    const names = new Map(requests.map((row) => [row.id, row.student_name]));
    const total = result.skipped.length;
    return (
      <Dialog open onOpenChange={(next) => !next && onClose(true)}>
        <DialogContent role="alertdialog">
          <BulkResultView
            title={t(`monitoring.devices.${action}_title`, { total: requests.length })}
            summary={`${summary(result.processed.length)} ${t("monitoring.devices.skipped", { total })}`}
            skipped={result.skipped.map(({ id, reason }) => ({
              id,
              label: names.get(id) ?? id,
              message: t(`monitoring.devices.reason.${reason}`),
            }))}
            onClose={() => onClose(true)}
          />
        </DialogContent>
      </Dialog>
    );
  }

  const only = requests.length === 1 ? requests[0] : undefined;
  return (
    <FormDialog
      open
      title={
        only
          ? t(`monitoring.devices.${action}_one`, { name: only.student_name })
          : t(`monitoring.devices.${action}_title`, { total: requests.length })
      }
      description={[
        t(`monitoring.devices.${action}_description`),
        left > 0 ? t("monitoring.devices.left", { total: left }) : "",
      ]
        .join(" ")
        .trim()}
      submitLabel={t(approve ? "monitoring.devices.approve" : "monitoring.devices.reject")}
      {...submit}
      onClose={() => onClose(false)}
    >
      {approve ? null : (
        <FormField
          id={REASON_ID}
          label={t("monitoring.devices.reason_label")}
          hint={t("monitoring.devices.reason_hint", { max: REASON_MAX })}
          error={errors.reason?.message}
        >
          <Input
            id={REASON_ID}
            {...reasonField}
            aria-invalid={!!errors.reason}
            aria-describedby={describedBy(REASON_ID, { hint: true, error: errors.reason })}
          />
        </FormField>
      )}
    </FormDialog>
  );
}
