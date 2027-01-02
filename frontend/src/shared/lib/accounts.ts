// Aksi akun yang dipakai halaman siswa dan halaman guru/staf.
import { api } from "@/shared/lib/api-client";

/** Membuka kunci login (AUTH-02). `users` = ID akun login; kiriman ulang aman. */
export async function unlockAccounts(users: string[]) {
  const { data } = await api.POST("/api/v1/admin/users/unlock", { body: { user_ids: users } });
  if (!data) throw new Error("respons kosong");
  return data;
}
