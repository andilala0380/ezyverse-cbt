// Konfigurasi enam tab data master (Q-138 opsi a): kolom, pencarian, field form, dan body API per
// entitas. Field form dikirim apa adanya ke server; validasi akhir dan galat 422 dari server.
import type { ReactNode } from "react";

import {
  academicYears,
  classes,
  examTypes,
  rooms,
  sessionSlots,
  subjects,
  type AcademicYear,
  type AcademicYearBody,
  type ClassBody,
  type CodedBody,
  type CodedItem,
  type SchoolClass,
  type SlotBody,
  type SlotItem,
} from "./api";

export const MASTER_TABS = [
  "academic_years",
  "classes",
  "subjects",
  "exam_types",
  "session_slots",
  "rooms",
] as const;
export type MasterTabKey = (typeof MASTER_TABS)[number];

export type FieldKind = "text" | "date" | "number";
export type FieldSpec = { name: string; kind: FieldKind; required: boolean; hint?: boolean };
export type FormValues = Record<string, string>;

/** Kolom tampilan: `field` untuk judul `master.fields.<field>`, `cell` untuk isi sel. */
export type ColumnSpec<T> = { field: string; cell: (row: T) => ReactNode };

export interface MasterEntity<T extends { id: string }> {
  key: MasterTabKey;
  list: () => Promise<T[]>;
  create: (values: FormValues) => Promise<unknown>;
  update: (id: string, values: FormValues) => Promise<unknown>;
  remove: (id: string) => Promise<void>;
  /** Nama item untuk judul dialog, label aksi, dan daftar pilihan. */
  label: (row: T) => string;
  /** Teks yang dicari (huruf besar/kecil diabaikan). */
  searchText: (row: T) => string;
  fields: readonly FieldSpec[];
  values: (row: T | null) => FormValues;
  columns: readonly ColumnSpec<T>[];
  /** Tahun ajaran aktif tidak bisa dihapus (server menjawab `validation_failed`). */
  deletable?: (row: T) => boolean;
  /** Tahun ajaran: *Jadikan aktif* (PATCH `is_active`, MST-07). */
  activate?: { can: (row: T) => boolean; run: (row: T) => Promise<unknown> };
}

/** Teks opsional: kosong → `null` (mengosongkan nilai lama saat menyunting). */
const optionalText = (value: string | undefined) => (value?.trim() ? value.trim() : null);
/** Angka opsional: kosong → `null`; bukan angka sudah ditolak skema form. */
const optionalNumber = (value: string | undefined) => (value?.trim() ? Number(value.trim()) : null);
const text = (value: string | undefined) => value?.trim() ?? "";
const shown = (value: string | number | null | undefined) =>
  value === null || value === undefined || value === "" ? "–" : String(value);

function yearBody(values: FormValues): AcademicYearBody {
  return {
    name: text(values.name),
    start_date: text(values.start_date),
    end_date: text(values.end_date),
  };
}

export type DateFormatter = (value: string) => string;

/** Tahun ajaran (MST-07): satu aktif per tenant; yang pertama otomatis aktif (Q-110). */
export function academicYearEntity(
  formatDate: DateFormatter,
  active: ReactNode,
): MasterEntity<AcademicYear> {
  return {
    key: "academic_years",
    list: academicYears.list,
    create: (values) => academicYears.create(yearBody(values)),
    update: (id, values) => academicYears.update(id, yearBody(values)),
    remove: academicYears.remove,
    label: (row) => row.name,
    searchText: (row) => row.name,
    fields: [
      { name: "name", kind: "text", required: true },
      { name: "start_date", kind: "date", required: true },
      { name: "end_date", kind: "date", required: true },
    ],
    values: (row) => ({
      name: row?.name ?? "",
      start_date: row?.start_date ?? "",
      end_date: row?.end_date ?? "",
    }),
    columns: [
      { field: "name", cell: (row) => row.name },
      { field: "start_date", cell: (row) => formatDate(row.start_date) },
      { field: "end_date", cell: (row) => formatDate(row.end_date) },
      { field: "is_active", cell: (row) => (row.is_active ? active : "–") },
    ],
    deletable: (row) => !row.is_active,
    activate: {
      can: (row) => !row.is_active,
      run: (row) => academicYears.update(row.id, { is_active: true }),
    },
  };
}

function classBody(values: FormValues): ClassBody {
  return {
    class_code: text(values.class_code),
    grade_level: optionalNumber(values.grade_level),
    major: optionalText(values.major),
  };
}

/** Kelas (MST-04): kode dinormalisasi server menjadi kapital dan tanda hubung (Q-111). */
export const classEntity: MasterEntity<SchoolClass> = {
  key: "classes",
  list: classes.list,
  create: (values) => classes.create(classBody(values)),
  update: (id, values) => classes.update(id, classBody(values)),
  remove: classes.remove,
  label: (row) => row.class_code,
  searchText: (row) => `${row.class_code} ${row.major ?? ""}`,
  fields: [
    { name: "class_code", kind: "text", required: true, hint: true },
    { name: "grade_level", kind: "number", required: true },
    { name: "major", kind: "text", required: false },
  ],
  values: (row) => ({
    class_code: row?.class_code ?? "",
    grade_level: row ? String(row.grade_level) : "",
    major: row?.major ?? "",
  }),
  columns: [
    { field: "class_code", cell: (row) => row.class_code },
    { field: "grade_level", cell: (row) => row.grade_level },
    { field: "major", cell: (row) => shown(row.major) },
  ],
};

type CodedApi = typeof subjects;

function codedBody(values: FormValues): CodedBody {
  return { code: text(values.code), name: text(values.name) };
}

/** Mapel dan jenis ujian (MST-09): kode dan nama. */
function codedEntity(key: MasterTabKey, source: CodedApi): MasterEntity<CodedItem> {
  return {
    key,
    list: source.list,
    create: (values) => source.create(codedBody(values)),
    update: (id, values) => source.update(id, codedBody(values)),
    remove: source.remove,
    label: (row) => `${row.code} · ${row.name}`,
    searchText: (row) => `${row.code} ${row.name}`,
    fields: [
      { name: "code", kind: "text", required: true },
      { name: "name", kind: "text", required: true },
    ],
    values: (row) => ({ code: row?.code ?? "", name: row?.name ?? "" }),
    columns: [
      { field: "code", cell: (row) => row.code },
      { field: "name", cell: (row) => row.name },
    ],
  };
}

export const subjectEntity = codedEntity("subjects", subjects);
export const examTypeEntity = codedEntity("exam_types", examTypes);

type SlotApi = typeof rooms;

function slotBody(values: FormValues): SlotBody {
  return { name: text(values.name), capacity: optionalNumber(values.capacity) };
}

/** Sesi ujian dan ruang ujian (MST-06): nama dan kapasitas. */
function slotEntity(key: MasterTabKey, source: SlotApi): MasterEntity<SlotItem> {
  return {
    key,
    list: source.list,
    create: (values) => source.create(slotBody(values)),
    update: (id, values) => source.update(id, slotBody(values)),
    remove: source.remove,
    label: (row) => row.name,
    searchText: (row) => row.name,
    fields: [
      { name: "name", kind: "text", required: true },
      { name: "capacity", kind: "number", required: false },
    ],
    values: (row) => ({
      name: row?.name ?? "",
      capacity: row?.capacity === null || row?.capacity === undefined ? "" : String(row.capacity),
    }),
    columns: [
      { field: "name", cell: (row) => row.name },
      { field: "capacity", cell: (row) => shown(row.capacity) },
    ],
  };
}

export const sessionSlotEntity = slotEntity("session_slots", sessionSlots);
export const roomEntity = slotEntity("rooms", rooms);
