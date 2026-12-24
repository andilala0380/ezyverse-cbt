// Cakupan penugasan (PRD 3.3; Q-140 a): label dengan nama rujukan dan isian cakupan di dialog
// penugasan. Nama dicocokkan dengan daftar ujian, kelas, mapel, dan ruang yang dimuat di browser;
// bila daftar tidak boleh dimuat atau rujukan tidak ditemukan (misalnya sudah dihapus), UUID-nya
// yang tampil.
import { useMemo } from "react";
import { Controller, type Control, type FieldErrors, type UseFormSetValue } from "react-hook-form";
import { useTranslation } from "react-i18next";

import { useCan } from "@/shared/lib/authz";
import { Button } from "@/shared/ui/button";
import { FormField } from "@/shared/ui/form-field";
import { OptionSelect, type Option } from "@/shared/ui/option-select";
import { SearchableSelect } from "@/shared/ui/searchable-select";

import type { Scope, ScopeClass, ScopeExam, ScopeRoom, ScopeSubject } from "../api";
import { useScopeClasses, useScopeExams, useScopeRooms, useScopeSubjects } from "../queries";
import {
  SCOPE_REFS,
  SCOPE_TYPES,
  isScopeType,
  type AssignValues,
  type ScopeRefField,
  type ScopeType,
} from "../schema";

type Lists = "exams" | "classes" | "subjects" | "rooms";

/** Daftar yang dibutuhkan setiap jenis cakupan. */
const LISTS: Record<ScopeType, readonly Lists[]> = {
  tenant: [],
  exam: ["exams"],
  exam_session: ["exams"],
  exam_room: ["exams", "rooms"],
  class: ["classes"],
  subject: ["subjects"],
};

/** Izin lihat yang dibutuhkan untuk memuat setiap daftar. */
const LIST_PERMISSION: Record<Lists, "exams:view" | "master:view"> = {
  exams: "exams:view",
  classes: "master:view",
  subjects: "master:view",
  rooms: "master:view",
};

function useScopeLists(needed: ReadonlySet<Lists>) {
  const canExams = useCan("exams:view");
  const canMaster = useCan("master:view");
  const allowed = (list: Lists) =>
    (LIST_PERMISSION[list] === "exams:view" ? canExams : canMaster) && needed.has(list);
  return {
    can: (list: Lists) => (LIST_PERMISSION[list] === "exams:view" ? canExams : canMaster),
    exams: useScopeExams(allowed("exams")),
    classes: useScopeClasses(allowed("classes")),
    subjects: useScopeSubjects(allowed("subjects")),
    rooms: useScopeRooms(allowed("rooms")),
  };
}

const examLabel = (exam: ScopeExam) => exam.title;
const classLabel = (item: ScopeClass) => item.class_code;
const subjectLabel = (item: ScopeSubject) => `${item.code} — ${item.name}`;
const roomLabel = (item: ScopeRoom) => item.name;

function byId<T extends { id: string }>(items: readonly T[] | undefined, id: string | null) {
  return id ? items?.find((item) => item.id === id) : undefined;
}

/** Bagian label: nama rujukan, atau UUID bila tidak ditemukan. */
type Part = { text: string; known: boolean };

function part(id: string, label: string | undefined): Part {
  return label ? { text: label, known: true } : { text: id, known: false };
}

/** Jenis cakupan dan rujukannya (BE §9.3). */
export function ScopeLabel({ scope }: { scope: Scope }) {
  const { t } = useTranslation();
  const type = isScopeType(scope.type) ? scope.type : null;
  const needed = useMemo(() => new Set(type ? LISTS[type] : []), [type]);
  const lists = useScopeLists(needed);
  const exam = byId(lists.exams.data, scope.exam_id ?? null);
  const parts: Part[] = [];
  if (scope.exam_id) parts.push(part(scope.exam_id, exam && examLabel(exam)));
  if (scope.session_slot_id) {
    const window = exam?.session_windows.find(
      (item) => item.session_slot_id === scope.session_slot_id,
    );
    parts.push(part(scope.session_slot_id, window?.session_slot_name));
  }
  if (scope.room_id) {
    const room = byId(lists.rooms.data, scope.room_id);
    parts.push(part(scope.room_id, room && roomLabel(room)));
  }
  if (scope.class_id) {
    const item = byId(lists.classes.data, scope.class_id);
    parts.push(part(scope.class_id, item && classLabel(item)));
  }
  if (scope.subject_id) {
    const item = byId(lists.subjects.data, scope.subject_id);
    parts.push(part(scope.subject_id, item && subjectLabel(item)));
  }
  return (
    <span>
      {t(`access.scope.${scope.type}`)}
      {parts.map((item, index) => (
        <span
          key={index}
          className={item.known ? "ml-1" : "ml-1 font-mono text-xs text-muted-foreground"}
        >
          {item.known ? `· ${item.text}` : item.text}
        </span>
      ))}
    </span>
  );
}

const REF_IDS: Record<ScopeRefField, string> = {
  exam_id: "assign-exam",
  session_slot_id: "assign-session",
  room_id: "assign-room",
  class_id: "assign-class",
  subject_id: "assign-subject",
};

const SCOPE_TYPE_ID = "assign-scope-type";

/**
 * Jenis cakupan lalu rujukannya. Jenis yang daftarnya tidak boleh dimuat (tanpa izin lihat) tidak
 * dapat dipilih; sesi diambil dari jadwal ujian terpilih; ruang dari Data Master, dan server yang
 * menilai apakah ruang dipakai ujian (PRD 3.4, Q-129).
 */
export function ScopeFields({
  control,
  errors,
  setValue,
  scopeType,
  examId,
}: {
  control: Control<AssignValues>;
  errors: FieldErrors<AssignValues>;
  setValue: UseFormSetValue<AssignValues>;
  scopeType: ScopeType;
  examId: string;
}) {
  const { t } = useTranslation();
  const needed = useMemo(() => new Set(LISTS[scopeType]), [scopeType]);
  const lists = useScopeLists(needed);
  // Izin dibaca untuk semua jenis agar pilihan yang tidak tersedia dapat disembunyikan.
  const available = (type: ScopeType) => LISTS[type].every((list) => lists.can(list));
  const typeOptions: Option[] = SCOPE_TYPES.filter(available).map((type) => ({
    value: type,
    label: t(`access.scope.${type}`),
  }));
  const someUnavailable = typeOptions.length < SCOPE_TYPES.length;
  const exam = byId(lists.exams.data, examId || null);

  const refOptions: Record<ScopeRefField, Option[]> = {
    exam_id: (lists.exams.data ?? []).map((item) => ({ value: item.id, label: examLabel(item) })),
    session_slot_id: (exam?.session_windows ?? []).map((item) => ({
      value: item.session_slot_id,
      label: item.session_slot_name,
    })),
    room_id: (lists.rooms.data ?? []).map((item) => ({ value: item.id, label: roomLabel(item) })),
    class_id: (lists.classes.data ?? []).map((item) => ({
      value: item.id,
      label: classLabel(item),
    })),
    subject_id: (lists.subjects.data ?? []).map((item) => ({
      value: item.id,
      label: subjectLabel(item),
    })),
  };
  const listOf: Record<ScopeRefField, Lists | null> = {
    exam_id: "exams",
    session_slot_id: "exams",
    room_id: "rooms",
    class_id: "classes",
    subject_id: "subjects",
  };
  const failed = LISTS[scopeType].filter((list) => lists[list].isError);
  const pending = (field: ScopeRefField) => {
    const list = listOf[field];
    return list ? lists[list].isPending : false;
  };

  const scopeTypeField = (
    <Controller
      control={control}
      name="scope_type"
      render={({ field }) => (
        <FormField
          id={SCOPE_TYPE_ID}
          label={t("access.fields.scope")}
          hint={someUnavailable ? t("access.assign.scope_unavailable") : undefined}
        >
          <OptionSelect
            id={SCOPE_TYPE_ID}
            options={typeOptions}
            value={field.value}
            onChange={(value) => {
              if (!value || !isScopeType(value)) return;
              field.onChange(value);
              for (const ref of Object.keys(REF_IDS) as ScopeRefField[]) {
                setValue(ref, "", { shouldDirty: true });
              }
            }}
            className="w-full"
          />
        </FormField>
      )}
    />
  );

  // Sesi bergantung pada jadwal ujian terpilih: ganti ujian mengosongkan sesi.
  const clearSession = () => setValue("session_slot_id", "", { shouldDirty: true });

  const refField = (name: ScopeRefField) => {
    const id = REF_IDS[name];
    const error = errors[name]?.message;
    const sessionWithoutExam = name === "session_slot_id" && !exam;
    return (
      <Controller
        key={name}
        control={control}
        name={name}
        render={({ field }) => (
          <FormField
            id={id}
            label={t(`access.assign.refs.${name}`)}
            hint={sessionWithoutExam ? t("access.assign.choose_exam_first") : undefined}
            error={error}
          >
            {name === "session_slot_id" ? (
              <OptionSelect
                id={id}
                options={refOptions[name]}
                value={field.value || null}
                onChange={(value) => field.onChange(value ?? "")}
                placeholder={t("access.assign.choose_ref")}
                disabled={sessionWithoutExam}
                invalid={!!error}
                className="w-full"
              />
            ) : (
              <SearchableSelect
                id={id}
                options={refOptions[name]}
                value={field.value || null}
                onChange={(value) => {
                  field.onChange(value ?? "");
                  if (name === "exam_id") clearSession();
                }}
                placeholder={
                  pending(name) ? t("common.status.loading") : t("access.assign.choose_ref")
                }
                emptyText={t("access.assign.ref_empty")}
                invalid={!!error}
                className="w-full"
              />
            )}
          </FormField>
        )}
      />
    );
  };

  return (
    <>
      {scopeTypeField}
      {SCOPE_REFS[scopeType].map(refField)}
      {failed.length > 0 ? (
        <div role="alert" className="flex items-center gap-2 text-sm text-destructive">
          <span>{t("access.assign.refs_failed")}</span>
          <Button
            type="button"
            variant="outline"
            size="sm"
            onClick={() => failed.forEach((list) => void lists[list].refetch())}
          >
            {t("common.actions.retry")}
          </Button>
        </div>
      ) : null}
    </>
  );
}
