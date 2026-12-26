// Form akun guru/staf (PRD MST-08; Q-142): aturan zod. Keunikan dan wewenang diperiksa server.
import { z } from "zod";

const required = z.string().trim().min(1, "required");
const name = required.max(100, "invalid");
const validPassword = (text: string) => text.length >= 8 && text.length <= 64;
/** Kosong = dibuat server. */
const password = z
  .string()
  .refine((text) => text === "" || validPassword(text), { message: "invalid" });

/** Peran staf sistem; `perm` = izin yang dibutuhkan pembuat akun. */
export const STAFF_ROLES: readonly { key: string; perm?: string }[] = [
  { key: "guru" },
  { key: "proktor" },
  { key: "pengawas" },
  { key: "koordinator_kurikulum" },
  { key: "operator" },
  { key: "admin_sekolah", perm: "access:manage" },
];

export const createSchema = z.object({
  username: required.regex(/^[A-Za-z0-9._-]{3,50}$/, "invalid"),
  name,
  role: required,
  password,
});
export type CreateValues = z.infer<typeof createSchema>;

export const nameSchema = z.object({ name });
export type NameValues = z.infer<typeof nameSchema>;

export const passwordSchema = z.object({ password });
/** Akun sendiri: sesi langsung dicabut, sehingga password buatan server tidak sempat dibaca. */
export const ownPasswordSchema = z.object({
  password: z.string().min(1, "required").refine(validPassword, { message: "invalid" }),
});
export type PasswordValues = z.infer<typeof passwordSchema>;
