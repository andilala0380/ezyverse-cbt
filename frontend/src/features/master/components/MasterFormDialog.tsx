// Form tambah dan ubah data master (FE §17): field dari konfigurasi entitas, galat 422 server
// dipetakan ke field lewat `details.fields`.
import { useState } from "react";
import { Controller, useForm } from "react-hook-form";
import { useTranslation } from "react-i18next";

import { errorMessage } from "@/shared/lib/api-client";
import { applyServerErrors, zodResolver } from "@/shared/lib/form";
import { FormDialog } from "@/shared/ui/form-dialog";
import { describedBy, FormField } from "@/shared/ui/form-field";
import { Input } from "@/shared/ui/input";

import type { FieldSpec, FormValues, MasterEntity } from "../entities";
import { useMasterMutation } from "../queries";
import { schemaOf } from "../schema";

const INPUT_TYPE: Record<FieldSpec["kind"], string> = {
  text: "text",
  date: "date",
  number: "text",
};
const INPUT_MODE: Record<FieldSpec["kind"], "numeric" | undefined> = {
  text: undefined,
  date: undefined,
  number: "numeric",
};

export function MasterFormDialog<T extends { id: string }>({
  entity,
  item,
  onClose,
}: {
  entity: MasterEntity<T>;
  /** `null` = tambah. */
  item: T | null;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const save = useMasterMutation(entity.key, (values: FormValues) =>
    item ? entity.update(item.id, values) : entity.create(values),
  );
  const form = useForm<FormValues>({
    resolver: zodResolver(schemaOf(entity.fields)),
    defaultValues: entity.values(item),
  });
  const { errors, isDirty } = form.formState;
  const [generalError, setGeneralError] = useState<string | null>(null);
  const names = entity.fields.map((field) => field.name);
  const entityName = t(`master.entity.${entity.key}`);

  const submit = form.handleSubmit(async (values) => {
    setGeneralError(null);
    try {
      await save.mutateAsync(values);
      onClose();
    } catch (error) {
      if (!applyServerErrors(error, form.setError, names)) setGeneralError(errorMessage(error));
    }
  });

  return (
    <FormDialog
      open
      title={
        item
          ? t("master.form.edit_title", { name: entity.label(item) })
          : t("master.form.create_title", { entity: entityName })
      }
      submitLabel={t("master.form.submit")}
      dirty={isDirty}
      pending={save.isPending}
      error={generalError}
      onSubmit={(event) => void submit(event)}
      onClose={onClose}
    >
      {entity.fields.map((spec) => {
        const id = `master-${entity.key}-${spec.name}`;
        const error = errors[spec.name];
        return (
          <Controller
            key={spec.name}
            control={form.control}
            name={spec.name}
            render={({ field }) => (
              <FormField
                id={id}
                label={t(`master.fields.${spec.name}`)}
                hint={spec.hint ? t(`master.hints.${spec.name}`) : undefined}
                error={error?.message}
              >
                <Input
                  id={id}
                  {...field}
                  type={INPUT_TYPE[spec.kind]}
                  inputMode={INPUT_MODE[spec.kind]}
                  autoComplete="off"
                  aria-required={spec.required}
                  aria-invalid={!!error}
                  aria-describedby={describedBy(id, { hint: spec.hint, error })}
                />
              </FormField>
            )}
          />
        );
      })}
    </FormDialog>
  );
}
