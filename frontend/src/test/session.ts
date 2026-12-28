// Sesi siswa sintetis untuk uji: token tanpa tanda tangan sah dengan klaim `sid` dan `tid`.
import { useSession } from "@/shared/lib/session";

export function signIn(user: string, tenant = "tenant-a"): void {
  const claims = btoa(JSON.stringify({ sid: `sesi-${user}`, tid: tenant })).replace(/=+$/, "");
  useSession.getState().setTokens({
    access_token: `kepala.${claims}.tanda-tangan`,
    token_type: "Bearer",
    expires_in: 900,
    user: { id: user, username: user, role: "siswa" },
    role_switch_required: false,
  });
}
