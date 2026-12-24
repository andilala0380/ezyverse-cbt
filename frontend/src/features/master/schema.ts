// Skema form data master (FE §17) dari daftar field entitas: wajib diisi dan angka bulat. Aturan
// lain (format kode, rentang tingkat, tanggal, keunikan) diperiksa server (`validation_failed`).
import { z, type ZodType } from "zod";

import type { FieldSpec, FormValues } from "./entities";

function rule(field: FieldSpec) {
  let value = z.string().trim();
  if (field.required) value = value.min(1, "required");
  if (field.kind === "number") value = value.regex(/^\d*$/, "invalid");
  return value;
}

export function schemaOf(fields: readonly FieldSpec[]): ZodType<FormValues> {
  return z.object(Object.fromEntries(fields.map((field) => [field.name, rule(field)])));
}
