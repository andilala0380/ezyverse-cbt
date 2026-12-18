// Form buat tenant (PLT-01, Q-102) dan ubah profil tenant (Q-104). Status diubah lewat menu status.
import { useState } from "react";
import { Controller, useForm, type Control, type FieldErrors } from "react-hook-form";
import { useTranslation } from "react-i18next";

import { errorMessage } from "@/shared/lib/api-client";
import { applyServerErrors, zodResolver } from "@/shared/lib/form";
import { FormDialog } from "@/shared/ui/form-dialog";
import { describedBy, FormField } from "@/shared/ui/form-field";
import { Input } from "@/shared/ui/input";
import { OptionSelect } from "@/shared/ui/option-select";

import type { CreatedTenant, Plan, Tenant } from "../api";
import { useCreateTenant, useUpdateTenant } from "../queries";
import {
  createTenantSchema,
  EDUCATION_LEVELS,
  tenantProfileSchema,
  TIMEZONES,
  type CreateTenantValues,
  type TenantProfileValues,
} from "../schema";

type ProfileFields = keyof TenantProfileValues;
const PROFILE_FIELDS: readonly ProfileFields[] = ["name", "education_level", "timezone", "plan_id"];
const CREDENTIAL_FIELDS = ["slug", "npsn", "admin_username"] as const;
const NAME_ID = "tenant-name";
const CREATE_FIELDS: readonly (keyof CreateTenantValues)[] = [
  ...PROFILE_FIELDS,
  "slug",
  "npsn",
  "admin_username",
];

function ProfileInputs({
  control,
  errors,
  plans,
}: {
  control: Control<TenantProfileValues>;
  errors: FieldErrors<TenantProfileValues>;
  plans: readonly Plan[];
}) {
  const { t } = useTranslation();
  const levels = EDUCATION_LEVELS.map((value) => ({
    value,
    label: t(`tenants.education_level.${value}`),
  }));
  const zones = TIMEZONES.map((value) => ({ value, label: t(`tenants.timezone.${value}`) }));
  const planOptions = plans.map((plan) => ({ value: plan.id, label: plan.name }));
  return (
    <>
      <Controller
        control={control}
        name="name"
        render={({ field }) => (
          <FormField id={NAME_ID} label={t("tenants.fields.name")} error={errors.name?.message}>
            <Input
              id={NAME_ID}
              {...field}
              aria-invalid={!!errors.name}
              aria-describedby={describedBy(NAME_ID, { error: errors.name })}
            />
          </FormField>
        )}
      />
      <Controller
        control={control}
        name="education_level"
        render={({ field }) => (
          <FormField
            id="tenant-level"
            label={t("tenants.fields.education_level")}
            error={errors.education_level?.message}
          >
            <OptionSelect
              id="tenant-level"
              options={levels}
              value={field.value ?? null}
              onChange={field.onChange}
              placeholder={t("tenants.form.choose")}
              invalid={!!errors.education_level}
              className="w-full"
            />
          </FormField>
        )}
      />
      <Controller
        control={control}
        name="timezone"
        render={({ field }) => (
          <FormField
            id="tenant-timezone"
            label={t("tenants.fields.timezone")}
            error={errors.timezone?.message}
          >
            <OptionSelect
              id="tenant-timezone"
              options={zones}
              value={field.value ?? null}
              onChange={field.onChange}
              placeholder={t("tenants.form.choose")}
              invalid={!!errors.timezone}
              className="w-full"
            />
          </FormField>
        )}
      />
      <Controller
        control={control}
        name="plan_id"
        render={({ field }) => (
          <FormField
            id="tenant-plan"
            label={t("tenants.fields.plan")}
            error={errors.plan_id?.message}
          >
            <OptionSelect
              id="tenant-plan"
              options={planOptions}
              value={field.value || null}
              onChange={field.onChange}
              placeholder={t("tenants.form.choose")}
              invalid={!!errors.plan_id}
              className="w-full"
            />
          </FormField>
        )}
      />
    </>
  );
}

/** Form buat tenant; `onCreated` menerima admin pertama untuk ditampilkan sekali. */
export function CreateTenantDialog({
  open,
  plans,
  onClose,
  onCreated,
}: {
  open: boolean;
  plans: readonly Plan[];
  onClose: () => void;
  onCreated: (created: CreatedTenant) => void;
}) {
  const { t } = useTranslation();
  const create = useCreateTenant();
  const form = useForm<CreateTenantValues>({
    resolver: zodResolver(createTenantSchema),
    defaultValues: { name: "", slug: "", npsn: "", plan_id: "", admin_username: "" },
  });
  const { errors, isDirty } = form.formState;
  const [generalError, setGeneralError] = useState<string | null>(null);

  const close = () => {
    form.reset();
    setGeneralError(null);
    onClose();
  };

  const submit = form.handleSubmit(async (values) => {
    setGeneralError(null);
    try {
      const created = await create.mutateAsync(values);
      form.reset();
      onCreated(created);
    } catch (error) {
      if (!applyServerErrors(error, form.setError, CREATE_FIELDS)) {
        setGeneralError(errorMessage(error));
      }
    }
  });

  return (
    <FormDialog
      open={open}
      title={t("tenants.create.title")}
      submitLabel={t("tenants.create.submit")}
      dirty={isDirty}
      pending={create.isPending}
      error={generalError}
      onSubmit={(event) => void submit(event)}
      onClose={close}
    >
      <ProfileInputs
        // Field profil sama dengan form ubah; `Control` invarian sehingga perlu penyempitan tipe.
        control={form.control as unknown as Control<TenantProfileValues>}
        errors={errors}
        plans={plans}
      />
      {CREDENTIAL_FIELDS.map((name) => (
        <Controller
          key={name}
          control={form.control}
          name={name}
          render={({ field }) => (
            <FormField
              id={`tenant-${name}`}
              label={t(`tenants.fields.${name}`)}
              hint={name === "slug" ? t("tenants.form.slug_hint") : undefined}
              error={errors[name]?.message}
            >
              <Input
                id={`tenant-${name}`}
                {...field}
                autoComplete="off"
                aria-invalid={!!errors[name]}
                aria-describedby={describedBy(`tenant-${name}`, {
                  hint: name === "slug",
                  error: errors[name],
                })}
              />
            </FormField>
          )}
        />
      ))}
    </FormDialog>
  );
}

/** Form ubah profil tenant (`PATCH /platform/tenants/:id`, Q-104). */
export function EditTenantDialog({
  tenant,
  plans,
  onClose,
}: {
  tenant: Tenant;
  plans: readonly Plan[];
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const update = useUpdateTenant();
  const form = useForm<TenantProfileValues>({
    resolver: zodResolver(tenantProfileSchema),
    defaultValues: {
      name: tenant.name,
      education_level: tenant.education_level as TenantProfileValues["education_level"],
      timezone: tenant.timezone as TenantProfileValues["timezone"],
      plan_id: tenant.plan_id,
    },
  });
  const { errors, isDirty } = form.formState;
  const [generalError, setGeneralError] = useState<string | null>(null);

  const submit = form.handleSubmit(async (values) => {
    setGeneralError(null);
    try {
      await update.mutateAsync({ id: tenant.id, body: values });
      onClose();
    } catch (error) {
      if (!applyServerErrors(error, form.setError, PROFILE_FIELDS)) {
        setGeneralError(errorMessage(error));
      }
    }
  });

  return (
    <FormDialog
      open
      title={t("tenants.edit.title", { name: tenant.name })}
      submitLabel={t("tenants.edit.submit")}
      dirty={isDirty}
      pending={update.isPending}
      error={generalError}
      onSubmit={(event) => void submit(event)}
      onClose={onClose}
    >
      <ProfileInputs control={form.control} errors={errors} plans={plans} />
    </FormDialog>
  );
}
