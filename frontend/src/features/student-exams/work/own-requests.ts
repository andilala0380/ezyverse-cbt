import { useSession } from "@/shared/lib/session";

import { SignedOut } from "./answer-saver";

export type OwnRequests = <T>(send: () => Promise<T>) => Promise<T>;

/**
 * Pengulang tetap berjalan setelah halaman ditinggalkan: jawaban, laporan, dan konfirmasi teguran tidak
 * boleh terkirim atas nama siswa lain yang masuk di komputer yang sama.
 */
export function ownRequests(): OwnRequests {
  const owner = useSession.getState().user?.id;
  return async (send) => {
    if (useSession.getState().user?.id !== owner) throw new SignedOut();
    return send();
  };
}
