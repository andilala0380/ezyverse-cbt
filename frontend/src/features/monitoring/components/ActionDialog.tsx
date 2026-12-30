// Dialog aksi pengawas pada satu peserta (PRD PRC-03..08; ADR-0028..0031; FE §17).
import { useMutation } from "@tanstack/react-query";
import { useRef, useState, type FormEvent } from "react";
import {
  Controller,
  useForm,
  type Control,
  type FieldValues,
  type Path,
  type UseFormReturn,
} from "react-hook-form";
import { useTranslation } from "react-i18next";

import { i18n } from "@/shared/i18n";
import { ApiError, errorMessage } from "@/shared/lib/api-client";
import { applyServerErrors, zodResolver } from "@/shared/lib/form";
import { BulkResultView } from "@/shared/ui/bulk-action-dialog";
import { Button } from "@/shared/ui/button";
import { ConfirmDialog } from "@/shared/ui/confirm-dialog";
import { Dialog, DialogContent } from "@/shared/ui/dialog";
import { FormDialog } from "@/shared/ui/form-dialog";
import { describedBy, FormField } from "@/shared/ui/form-field";
import { Input } from "@/shared/ui/input";
import { Textarea } from "@/shared/ui/textarea";
import { toast } from "@/shared/ui/toast";

import {
  extendSchema,
  MESSAGE_MAX,
  MINUTE_PRESETS,
  MINUTES_MAX,
  REASON_MAX,
  reopenSchema,
  warnSchema,
  type Action,
} from "../actions";
import { extendTime, forceSubmit, kick, reopen, unblock, warn, type Participant } from "../api";
import { named, type Named } from "../bulk";

const MESSAGE_ID = "action-message";
const MINUTES_ID = "action-minutes";
const REASON_ID = "action-reason";
const NUMERIC = { inputMode: "numeric", autoComplete: "off" } as const;

type Target = { exam: string; id: string; name: string };
type DialogProps = {
  target: Target;
  onClose: () => void;
  /** Aksi berhasil, dengan pesan untuk ditampilkan. */
  onDone: (message: string) => void;
};

/** Status peserta berubah saat dialog terbuka: sebutkan statusnya sekarang. */
function failure(error: unknown): string {
  if (error instanceof ApiError && error.code === "invalid_transition") {
    const status = error.details.status;
    if (typeof status === "string") {
      return i18n.t("monitoring.actions.status_changed", {
        status: i18n.t(`monitoring.status.${status}`),
      });
    }
  }
  return errorMessage(error);
}

/** Kirim form: galat 422 masuk ke fieldnya di `fields`, galat lain menjadi pesan umum. */
function useSubmit<T extends FieldValues>(
  form: UseFormReturn<T>,
  fields: readonly Path<T>[],
  run: (values: T) => Promise<void>,
  explain: (error: unknown) => string = failure,
) {
  const [error, setError] = useState<string | null>(null);
  const mutation = useMutation({
    mutationFn: run,
    onMutate: () => setError(null),
    onError: (cause) => {
      if (!applyServerErrors(cause, form.setError, fields)) setError(explain(cause));
    },
  });
  return {
    error,
    pending: mutation.isPending,
    dirty: form.formState.isDirty,
    onSubmit: (event: FormEvent<HTMLFormElement>) =>
      void form.handleSubmit((values) => mutation.mutate(values))(event),
  };
}

function WarnDialog({ target, presets, onClose, onDone }: DialogProps & { presets: string[] }) {
  const { t } = useTranslation();
  const form = useForm({ resolver: zodResolver(warnSchema), defaultValues: { message: "" } });
  const { errors } = form.formState;
  const submit = useSubmit(form, ["message"], async ({ message }) => {
    await warn(target.exam, target.id, message);
    onDone(t("monitoring.actions.done.warn", { name: target.name }));
  });
  return (
    <FormDialog
      open
      title={t("monitoring.actions.warn_title", { name: target.name })}
      description={t("monitoring.actions.warn_description")}
      submitLabel={t("monitoring.actions.send")}
      {...submit}
      onClose={onClose}
    >
      <Controller
        control={form.control}
        name="message"
        render={({ field }) => (
          <>
            {presets.length > 0 ? (
              <div
                role="group"
                aria-label={t("monitoring.actions.presets")}
                className="flex flex-col gap-1.5"
              >
                {presets.map((preset) => (
                  <Button
                    key={preset}
                    type="button"
                    variant={field.value === preset ? "default" : "outline"}
                    aria-pressed={field.value === preset}
                    className="h-auto justify-start py-1.5 text-left whitespace-normal"
                    onClick={() => field.onChange(preset)}
                  >
                    {preset}
                  </Button>
                ))}
              </div>
            ) : null}
            <FormField
              id={MESSAGE_ID}
              label={t("monitoring.actions.message")}
              hint={t("monitoring.actions.max_length", { max: MESSAGE_MAX })}
              error={errors.message?.message}
            >
              <Textarea
                id={MESSAGE_ID}
                {...field}
                aria-required
                aria-invalid={!!errors.message}
                aria-describedby={describedBy(MESSAGE_ID, { hint: true, error: errors.message })}
              />
            </FormField>
          </>
        )}
      />
    </FormDialog>
  );
}

/** Tombol bantu dan isian menit; `min` 0 menawarkan *Tanpa tambahan*. */
function MinutesField<T extends { minutes: string }>({
  control,
  min,
}: {
  control: Control<T>;
  min: 0 | 1;
}) {
  const { t } = useTranslation();
  const options = min === 0 ? [0, ...MINUTE_PRESETS] : MINUTE_PRESETS;
  return (
    <Controller
      control={control as unknown as Control<{ minutes: string }>}
      name="minutes"
      render={({ field, fieldState: { error } }) => (
        <FormField
          id={MINUTES_ID}
          label={t("monitoring.actions.minutes")}
          hint={t("monitoring.actions.minutes_hint", { min, max: MINUTES_MAX })}
          error={error?.message}
        >
          <div
            role="group"
            aria-label={t("monitoring.actions.minute_presets")}
            className="flex flex-wrap gap-1.5"
          >
            {options.map((value) => (
              <Button
                key={value}
                type="button"
                size="sm"
                variant={field.value === String(value) ? "default" : "outline"}
                aria-pressed={field.value === String(value)}
                onClick={() => field.onChange(String(value))}
              >
                {value === 0
                  ? t("monitoring.actions.no_extra")
                  : t("monitoring.actions.plus_minutes", { minutes: value })}
              </Button>
            ))}
          </div>
          <Input
            id={MINUTES_ID}
            {...field}
            {...NUMERIC}
            aria-required
            aria-invalid={!!error}
            aria-describedby={describedBy(MINUTES_ID, { hint: true, error })}
          />
        </FormField>
      )}
    />
  );
}

/** Kunci yang sama untuk kiriman ulang yang isinya sama, sehingga waktu tidak bertambah dua kali. */
function useKeyOf(): (body: object) => string {
  const last = useRef<{ body: string; key: string } | null>(null);
  return (body) => {
    const text = JSON.stringify(body);
    if (last.current?.body !== text) last.current = { body: text, key: crypto.randomUUID() };
    return last.current.key;
  };
}

function ExtendForm({
  title,
  description,
  onSend,
  onClose,
}: {
  title: string;
  description?: string;
  onSend: (body: { minutes: number; reason: string | null }, key: string) => Promise<void>;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const keyOf = useKeyOf();
  const form = useForm({
    resolver: zodResolver(extendSchema),
    defaultValues: { minutes: "", reason: "" },
  });
  const reason = form.register("reason");
  const { errors } = form.formState;
  const submit = useSubmit(form, ["minutes", "reason"], async (values) => {
    const minutes = Number(values.minutes);
    const body = { minutes, reason: values.reason || null };
    await onSend(body, keyOf(body));
  });
  return (
    <FormDialog
      open
      title={title}
      description={description}
      submitLabel={t("monitoring.actions.extend_time")}
      {...submit}
      onClose={onClose}
    >
      <MinutesField control={form.control} min={1} />
      <FormField
        id={REASON_ID}
        label={t("monitoring.actions.reason")}
        hint={t("monitoring.actions.max_length", { max: REASON_MAX })}
        error={errors.reason?.message}
      >
        <Input
          id={REASON_ID}
          {...reason}
          autoComplete="off"
          aria-invalid={!!errors.reason}
          aria-describedby={describedBy(REASON_ID, { hint: true, error: errors.reason })}
        />
      </FormField>
    </FormDialog>
  );
}

function ExtendDialog({ target, onClose, onDone }: DialogProps) {
  const { t } = useTranslation();
  return (
    <ExtendForm
      title={t("monitoring.actions.extend_time_title", { name: target.name })}
      onClose={onClose}
      onSend={async (body, key) => {
        await extendTime(target.exam, target.id, body, key);
        const { minutes } = body;
        onDone(t("monitoring.actions.done.extend_time", { name: target.name, minutes }));
      }}
    />
  );
}

/** *Tambah Waktu Semua* (PRC-04): semua siswa di sesi yang sedang berjalan. */
export function ExtendAllDialog({
  exam,
  participants,
  onClose,
  onChanged,
}: {
  exam: string;
  participants: readonly Participant[];
  onClose: () => void;
  onChanged: () => void;
}) {
  const { t } = useTranslation();
  const [result, setResult] = useState<{ minutes: number; skipped: Named[] } | null>(null);
  const title = t("monitoring.bulk.extend_time.title");
  if (result) {
    return (
      <Dialog open onOpenChange={(next) => !next && onClose()}>
        <DialogContent role="alertdialog">
          <BulkResultView
            title={title}
            summary={t("monitoring.bulk.extend_time.partly", { minutes: result.minutes })}
            skipped={result.skipped}
            onClose={onClose}
          />
        </DialogContent>
      </Dialog>
    );
  }
  return (
    <ExtendForm
      title={title}
      description={t("monitoring.bulk.extend_time.description")}
      onClose={onClose}
      onSend={async (body, key) => {
        const { skipped } = await extendTime(exam, null, body, key);
        const { minutes } = body;
        onChanged();
        if (skipped.length > 0) {
          const explain = (reason: string) => t(`monitoring.bulk.reason.${reason}`);
          setResult({ minutes, skipped: named(skipped, participants, explain) });
          return;
        }
        succeed(t("monitoring.bulk.extend_time.done", { minutes }));
        onClose();
      }}
    />
  );
}

/** Menit terkecil yang cukup dari `no_time_left` (ADR-0030). */
function neededMinutes(error: unknown): number | null {
  if (!(error instanceof ApiError) || error.code !== "no_time_left") return null;
  const needed = error.details.needed_minutes;
  return typeof needed === "number" ? needed : null;
}

function ReopenDialog({ target, onClose, onDone }: DialogProps) {
  const { t } = useTranslation();
  const form = useForm({ resolver: zodResolver(reopenSchema), defaultValues: { minutes: "0" } });
  const [impossible, setImpossible] = useState(false);
  const submit = useSubmit(
    form,
    ["minutes"],
    async ({ minutes }) => {
      await reopen(target.exam, target.id, Number(minutes));
      onDone(t("monitoring.actions.done.reopen", { name: target.name }));
    },
    (error) => {
      const needed = neededMinutes(error);
      if (needed === null) return failure(error);
      if (needed > MINUTES_MAX) {
        setImpossible(true);
        return t("monitoring.actions.needed_too_long", { needed, max: MINUTES_MAX });
      }
      form.setValue("minutes", String(needed), { shouldDirty: true });
      return t("monitoring.actions.needed", { needed });
    },
  );
  return (
    <FormDialog
      open
      title={t("monitoring.actions.reopen_title", { name: target.name })}
      description={t("monitoring.actions.reopen_description")}
      submitLabel={t("monitoring.actions.reopen")}
      submitDisabled={impossible}
      {...submit}
      onClose={onClose}
    >
      <MinutesField control={form.control} min={0} />
    </FormDialog>
  );
}

const succeed = (title: string) => toast.add({ title, type: "success" });

const CONFIRMED = { unblock, force_submit: forceSubmit, kick };

function ConfirmActionDialog({
  action,
  target,
  onClose,
  onDone,
}: DialogProps & { action: keyof typeof CONFIRMED }) {
  const { t } = useTranslation();
  const run = useMutation({
    mutationFn: () => CONFIRMED[action](target.exam, target.id),
    onSuccess: () => onDone(t(`monitoring.actions.done.${action}`, { name: target.name })),
  });
  return (
    <ConfirmDialog
      open
      destructive={action !== "unblock"}
      title={t(`monitoring.actions.${action}_title`, { name: target.name })}
      description={t(`monitoring.actions.${action}_description`)}
      confirmLabel={t(`monitoring.actions.${action}`)}
      pending={run.isPending}
      error={run.error ? failure(run.error) : null}
      onConfirm={() => run.mutate()}
      onCancel={onClose}
    />
  );
}

export default function ActionDialog({
  action,
  target,
  presets,
  onClose,
  onChanged,
}: {
  action: Action;
  target: Target;
  presets: string[];
  onClose: () => void;
  /** Aksi berhasil dan mengubah daftar peserta. */
  onChanged: () => void;
}) {
  const done = (title: string) => {
    succeed(title);
    if (action !== "warn") onChanged();
    onClose();
  };
  const shared = { target, onClose, onDone: done };
  switch (action) {
    case "warn":
      return <WarnDialog {...shared} presets={presets} />;
    case "extend_time":
      return <ExtendDialog {...shared} />;
    case "reopen":
      return <ReopenDialog {...shared} />;
    default:
      return <ConfirmActionDialog {...shared} action={action} />;
  }
}
