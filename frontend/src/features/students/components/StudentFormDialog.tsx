// Form tambah dan ubah siswa (PRD MST-01, MST-05; Q-144 opsi a). Sesi dan ruang yang diketik baru
// dibuat di master saat form disimpan. Nilai lama yang sudah dihapus dari master tetap tampil.
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { Fragment, useState, type ReactNode } from "react";
import { Controller, useForm } from "react-hook-form";
import { useTranslation } from "react-i18next";

import { errorMessage } from "@/shared/lib/api-client";
import { applyServerErrors, fieldErrors, zodResolver } from "@/shared/lib/form";
import { FormDialog } from "@/shared/ui/form-dialog";
import { describedBy, FormField } from "@/shared/ui/form-field";
import { Input } from "@/shared/ui/input";
import type { Option } from "@/shared/ui/option-select";
import { SearchableSelect } from "@/shared/ui/searchable-select";

import { createStudent, updateStudent, type SlotItem, type SlotKind, type Student } from "../api";
import { studentKeys, useEnsureSlot, type StudentOptions } from "../queries";
import {
  createBody,
  STUDENT_FIELDS,
  studentSchema,
  studentValues,
  updateBody,
  type StudentFormValues,
} from "../schema";

const REQUIRED: readonly (keyof StudentFormValues)[] = ["username", "name", "class_id"];
const HINTS: readonly (keyof StudentFormValues)[] = [
  "username",
  "nisn",
  "session_slot_id",
  "room_id",
  "religion",
  "password",
];

const FIELD_ORDER: readonly (keyof StudentFormValues)[] = [
  "name",
  "username",
  "nisn",
  "class_id",
  "session_slot_id",
  "room_id",
  "religion",
  "password",
];

const INPUT_MODE: Partial<Record<keyof StudentFormValues, "numeric">> = { nisn: "numeric" };

type SlotField = "session_slot_id" | "room_id";
type SelectField = "class_id" | SlotField;
const isSelect = (name: string): name is SelectField =>
  name === "class_id" || name === "session_slot_id" || name === "room_id";
const SLOT_KIND: Record<SlotField, SlotKind> = {
  session_slot_id: "session_slots",
  room_id: "rooms",
};

/** Kegagalan membuat sesi/ruang baru, agar galatnya tampil di field yang mengetiknya. */
class SlotError extends Error {
  readonly field: SlotField;
  readonly source: unknown;

  constructor(field: SlotField, source: unknown) {
    super("gagal membuat sesi atau ruang");
    this.field = field;
    this.source = source;
  }
}

export function StudentFormDialog({
  student,
  options,
  onClose,
}: {
  /** `null` = tambah. */
  student: Student | null;
  options: StudentOptions;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const client = useQueryClient();
  const ensureSlot = useEnsureSlot();
  const [generalError, setGeneralError] = useState<string | null>(null);
  const form = useForm<StudentFormValues>({
    resolver: zodResolver(studentSchema),
    defaultValues: studentValues(student),
  });
  const { errors, isDirty } = form.formState;

  /** ID untuk nilai form: dari master, nilai lama siswa, atau entri baru. */
  const slotId = async (field: SlotField, value: string, items: SlotItem[] | undefined) => {
    if (!value || value === student?.[field] || items?.some((item) => item.id === value)) {
      return value;
    }
    try {
      const slot = await ensureSlot(SLOT_KIND[field], value);
      form.setValue(field, slot.id, { shouldDirty: true });
      return slot.id;
    } catch (error) {
      throw new SlotError(field, error);
    }
  };

  const save = useMutation({
    mutationFn: async (values: StudentFormValues) => {
      const session_slot_id = await slotId(
        "session_slot_id",
        values.session_slot_id,
        options.sessionSlots.data,
      );
      const room_id = await slotId("room_id", values.room_id, options.rooms.data);
      const resolved = { ...values, session_slot_id, room_id };
      if (!student) return createStudent(createBody(resolved));
      const body = updateBody(student, resolved);
      return Object.keys(body).length ? updateStudent(student.id, body) : student;
    },
    onSuccess: () => client.invalidateQueries({ queryKey: studentKeys.lists }),
  });

  const submit = form.handleSubmit(async (values) => {
    setGeneralError(null);
    try {
      await save.mutateAsync(values);
      onClose();
    } catch (error) {
      if (error instanceof SlotError) {
        const code = fieldErrors(error.source)[0]?.code;
        if (code) form.setError(error.field, { type: "server", message: code });
        else setGeneralError(errorMessage(error.source));
      } else if (!applyServerErrors(error, form.setError, STUDENT_FIELDS)) {
        setGeneralError(errorMessage(error));
      }
    }
  });

  /** Pilihan master, ditambah nilai lama siswa yang sudah tidak ada di sana. */
  const withStale = (
    items: Option[],
    loaded: boolean,
    id: string | null | undefined,
    name: string | null | undefined,
  ): Option[] => {
    if (!id || !name || items.some((item) => item.value === id)) return items;
    return [...items, { value: id, label: loaded ? t("students.form.stale", { name }) : name }];
  };
  const slotOptions = (items: SlotItem[] | undefined) =>
    (items ?? []).map((item) => ({ value: item.id, label: item.name }));
  const choices: Record<SelectField, Option[]> = {
    class_id: withStale(
      (options.classes.data ?? []).map((item) => ({ value: item.id, label: item.class_code })),
      options.classes.isSuccess,
      student?.class_id,
      student?.class_code,
    ),
    session_slot_id: withStale(
      slotOptions(options.sessionSlots.data),
      options.sessionSlots.isSuccess,
      student?.session_slot_id,
      student?.session_slot_name,
    ),
    room_id: withStale(
      slotOptions(options.rooms.data),
      options.rooms.isSuccess,
      student?.room_id,
      student?.room_name,
    ),
  };

  const wrap = (
    name: keyof StudentFormValues,
    render: (props: {
      id: string;
      invalid: boolean;
      required: boolean;
      describedBy: string | undefined;
    }) => ReactNode,
  ) => {
    const id = `student-${name}`;
    const error = errors[name]?.message;
    const hint = HINTS.includes(name) ? t(`students.hints.${name}`) : undefined;
    return (
      <FormField id={id} label={t(`students.fields.${name}`)} hint={hint} error={error}>
        {render({
          id,
          invalid: Boolean(error),
          required: REQUIRED.includes(name),
          describedBy: describedBy(id, { hint, error }),
        })}
      </FormField>
    );
  };

  const textField = (name: keyof StudentFormValues) => (
    <Controller
      control={form.control}
      name={name}
      render={({ field }) => (
        <>
          {wrap(name, (props) => (
            <Input
              {...field}
              id={props.id}
              inputMode={INPUT_MODE[name]}
              autoComplete="off"
              aria-required={props.required}
              aria-invalid={props.invalid}
              aria-describedby={props.describedBy}
            />
          ))}
        </>
      )}
    />
  );

  const selectField = (name: SelectField) => (
    <Controller
      control={form.control}
      name={name}
      render={({ field }) => (
        <>
          {wrap(name, (props) => (
            <SearchableSelect
              id={props.id}
              options={choices[name]}
              value={field.value || null}
              onChange={(value) => field.onChange(value ?? "")}
              emptyText={t("students.form.no_options")}
              invalid={props.invalid}
              required={props.required}
              describedBy={props.describedBy}
              allowCustom={name !== "class_id"}
              clearable={name !== "class_id"}
            />
          ))}
        </>
      )}
    />
  );

  return (
    <FormDialog
      open
      title={
        student
          ? t("students.form.edit_title", { name: student.name })
          : t("students.form.create_title")
      }
      submitLabel={t("students.form.submit")}
      dirty={isDirty}
      pending={save.isPending}
      error={generalError}
      onSubmit={(event) => void submit(event)}
      onClose={onClose}
    >
      <div className="grid gap-4 sm:grid-cols-2">
        {FIELD_ORDER.filter((name) => !student || name !== "password").map((name) => (
          <Fragment key={name}>{isSelect(name) ? selectField(name) : textField(name)}</Fragment>
        ))}
      </div>
    </FormDialog>
  );
}
