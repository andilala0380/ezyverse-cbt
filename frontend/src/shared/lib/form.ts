// Pola form (FE §17): react-hook-form + skema zod. Resolver zod ditulis di sini (bukan
// `@hookform/resolvers`, yang tidak ada di FE §2), dan galat 422 server dipetakan ke field.
import type { FieldErrors, FieldValues, Path, Resolver, UseFormSetError } from "react-hook-form";
import type { ZodType } from "zod";

import { ApiError } from "@/shared/lib/api-client";

type Issue = { type: string; message: string };

/** Menaruh galat di jalurnya (`options`, 1, `content`) seperti bentuk `errors` react-hook-form. */
function putError(errors: object, path: readonly PropertyKey[], issue: Issue): void {
  let node = errors as Record<PropertyKey, unknown>;
  path.slice(0, -1).forEach((key, index) => {
    node[key] ??= typeof path[index + 1] === "number" ? [] : {};
    node = node[key] as Record<PropertyKey, unknown>;
  });
  const last = path.at(-1);
  if (last !== undefined) node[last] ??= issue;
}

/**
 * Resolver zod. Pesan galat zod berisi kode validasi (`required`, `invalid`, …) yang ditampilkan
 * lewat `common.validation.<kode>`.
 */
export function zodResolver<T extends FieldValues>(schema: ZodType<T>): Resolver<T> {
  return async (values) => {
    const result = await schema.safeParseAsync(values);
    if (result.success) return { values: result.data, errors: {} };
    const errors: FieldErrors<T> = {};
    for (const issue of result.error.issues) {
      putError(errors, issue.path, { type: issue.code, message: issue.message });
    }
    return { values: {}, errors };
  };
}

export type FieldError = { field: string; code: string };

/** Galat 422 `details.fields` (BE §7.1); kosong untuk galat lain. */
export function fieldErrors(error: unknown): FieldError[] {
  if (!(error instanceof ApiError) || error.code !== "validation_failed") return [];
  const fields = error.details.fields;
  if (!Array.isArray(fields)) return [];
  return fields.filter(
    (item): item is FieldError =>
      typeof item === "object" &&
      item !== null &&
      typeof (item as FieldError).field === "string" &&
      typeof (item as FieldError).code === "string",
  );
}

/**
 * Galat 422 `details.fields` (BE §7.1) ke field form yang dikenal. `true` bila ada yang
 * dipetakan; galat lain ditampilkan pemanggil sebagai pesan umum dari server.
 */
export function applyServerErrors<T extends FieldValues>(
  error: unknown,
  setError: UseFormSetError<T>,
  known: readonly Path<T>[],
): boolean {
  let mapped = false;
  for (const { field, code } of fieldErrors(error)) {
    const name = known.find((candidate) => candidate === field);
    if (!name) continue;
    setError(name, { type: "server", message: code });
    mapped = true;
  }
  return mapped;
}
