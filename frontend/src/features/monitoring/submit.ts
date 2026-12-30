// Pengiriman form tindakan pengawas: galat per field, galat umum, dan kunci kiriman ulang.
import { useMutation } from "@tanstack/react-query";
import { useRef, useState, type FormEvent } from "react";
import type { FieldValues, Path, UseFormReturn } from "react-hook-form";

import { i18n } from "@/shared/i18n";
import { ApiError, errorMessage } from "@/shared/lib/api-client";
import { applyServerErrors } from "@/shared/lib/form";

/** Status peserta berubah saat dialog terbuka: sebutkan statusnya sekarang. */
export function failure(error: unknown): string {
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
export function useSubmit<T extends FieldValues>(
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

/** Kunci yang sama untuk kiriman ulang yang isinya sama, sehingga waktu tidak bertambah dua kali. */
export function useKeyOf(): (body: object) => string {
  const last = useRef<{ body: string; key: string } | null>(null);
  return (body) => {
    const text = JSON.stringify(body);
    if (last.current?.body !== text) last.current = { body: text, key: crypto.randomUUID() };
    return last.current.key;
  };
}
