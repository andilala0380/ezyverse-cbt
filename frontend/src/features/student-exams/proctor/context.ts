import { createContext, use, useEffect } from "react";

import type { ProctorWarning } from "./events";

export type ProctorNoticesValue = {
  /** Pemberitahuan pengawas sedang tampil; dialog halaman menunggu di belakangnya. */
  showing: boolean;
  /** Teguran dari `/state`; yang sudah pernah diterima diabaikan. */
  receive: (examId: string, warnings: ProctorWarning[]) => void;
  /** Menahan pemberitahuan baru sampai fungsi hasilnya dipanggil. */
  hold: () => () => void;
};

export const ProctorNoticesContext = createContext<ProctorNoticesValue>({
  showing: false,
  receive: () => undefined,
  hold: () => () => undefined,
});

export const useProctorNotices = () => use(ProctorNoticesContext);

/** Menahan pemberitahuan selama `active`, misalnya saat jawaban terakhir sedang dikumpulkan. */
export function useHoldNotices(active: boolean): void {
  const { hold } = useProctorNotices();
  useEffect(() => (active ? hold() : undefined), [active, hold]);
}
