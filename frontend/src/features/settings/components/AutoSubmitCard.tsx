// *Kumpulkan otomatis saat waktu habis* (PRD PRC-11, Q-172): menyalakan selalu lewat konfirmasi yang
// menyebut jumlah siswa yang langsung dikumpulkan; mematikan langsung berlaku.
import { useId, useState } from "react";
import { useTranslation } from "react-i18next";

import { errorMessage } from "@/shared/lib/api-client";
import { useCan } from "@/shared/lib/authz";
import { Button } from "@/shared/ui/button";
import { ConfirmDialog } from "@/shared/ui/confirm-dialog";
import { CheckCircleIcon } from "@/shared/ui/icons";
import { SettingCard } from "@/shared/ui/setting-card";
import { Switch } from "@/shared/ui/switch";

import type { AutoSubmitPreview } from "../api";
import { useAutoSubmitPreview, useUpdateSettings } from "../queries";

export function AutoSubmitCard({ enabled }: { enabled: boolean }) {
  const { t } = useTranslation();
  const canChange = useCan("settings:security");
  const [asking, setAsking] = useState(false);
  const save = useUpdateSettings();
  const failed = save.error ? errorMessage(save.error) : undefined;

  const change = (next: boolean) => {
    save.reset();
    if (next) setAsking(true);
    else save.mutate({ auto_submit_expired: false });
  };
  const close = () => {
    save.reset();
    setAsking(false);
  };

  return (
    <>
      <SettingCard
        icon={<CheckCircleIcon />}
        title={t("settings.auto_submit.title")}
        description={t("settings.auto_submit.description")}
        error={asking ? undefined : failed}
      >
        {(a11y) => (
          <Switch
            {...a11y}
            checked={enabled}
            onCheckedChange={change}
            disabled={!canChange || save.isPending}
          />
        )}
      </SettingCard>
      {asking ? (
        <EnableDialog
          pending={save.isPending}
          error={failed}
          onConfirm={() => save.mutate({ auto_submit_expired: true }, { onSuccess: close })}
          onCancel={close}
        />
      ) : null}
    </>
  );
}

function EnableDialog({
  pending,
  error,
  onConfirm,
  onCancel,
}: {
  pending: boolean;
  error?: string;
  onConfirm: () => void;
  onCancel: () => void;
}) {
  const { t } = useTranslation();
  const preview = useAutoSubmitPreview();
  return (
    <ConfirmDialog
      open
      title={t("settings.auto_submit.confirm_title")}
      description={t("settings.auto_submit.confirm_description")}
      confirmLabel={t("settings.auto_submit.confirm")}
      pending={pending}
      blocked={!preview.isSuccess}
      error={error}
      onConfirm={onConfirm}
      onCancel={onCancel}
    >
      <div className="text-sm" aria-live="polite" aria-busy={preview.isPending}>
        {preview.isSuccess ? (
          <Affected preview={preview.data} />
        ) : preview.isError ? (
          <div className="flex flex-col items-start gap-2">
            <p className="text-destructive">{errorMessage(preview.error)}</p>
            <Button variant="outline" size="sm" onClick={() => void preview.refetch()}>
              {t("common.actions.retry")}
            </Button>
          </div>
        ) : (
          <p className="text-muted-foreground">{t("settings.auto_submit.counting")}</p>
        )}
      </div>
    </ConfirmDialog>
  );
}

function Affected({ preview }: { preview: AutoSubmitPreview }) {
  const { t } = useTranslation();
  const labelId = useId();
  if (preview.total === 0) return <p>{t("settings.auto_submit.none")}</p>;
  return (
    <div className="flex flex-col gap-2">
      <p id={labelId} className="font-medium">
        {t("settings.auto_submit.affected", { total: preview.total })}
      </p>
      <ul
        aria-labelledby={labelId}
        // eslint-disable-next-line jsx-a11y/no-noninteractive-tabindex
        tabIndex={0}
        className="max-h-48 list-disc overflow-y-auto rounded-lg border border-border py-2 pr-3 pl-7 outline-none focus-visible:ring-3 focus-visible:ring-ring/50"
      >
        {preview.exams.map((exam) => (
          <li key={exam.exam_id}>
            {t("settings.auto_submit.affected_exam", { title: exam.title, total: exam.count })}
          </li>
        ))}
      </ul>
    </div>
  );
}
