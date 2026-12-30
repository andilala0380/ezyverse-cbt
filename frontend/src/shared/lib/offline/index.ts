// Pintu ke database ujian di perangkat (FE §11.3). Bila IndexedDB tidak tersedia (mode privat, diblokir
// kebijakan, penuh, menggantung), ujian tetap berjalan dengan jawaban di memori: setiap fungsi di sini
// selesai paling lama `WAIT_MS` dan tidak pernah gagal.
import { claimOf, useSession } from "@/shared/lib/session";

import type { LocalAck, LocalExam } from "./exam-db";
import { inTime } from "./in-time";

export type { LocalAck, LocalAnswer, LocalExam, LocalReport } from "./exam-db";
export { dropExamImages, keepExamImages } from "./exam-images";

/** `ezcbt-exam-<tenantId>-<userId>`, atau `null` tanpa sesi siswa. */
function databaseName(): string | null {
  const { accessToken, user } = useSession.getState();
  const tenant = accessToken === null ? null : claimOf(accessToken, "tid");
  return tenant !== null && user ? `ezcbt-exam-${tenant}-${user.id}` : null;
}

async function withDb<T>(
  fallback: T,
  run: (lib: typeof import("./exam-db"), name: string) => Promise<T>,
): Promise<T> {
  const name = databaseName();
  if (name === null) return fallback;
  try {
    return await inTime(import("./exam-db").then((lib) => run(lib, name)));
  } catch {
    return fallback;
  }
}

/**
 * Data peserta di perangkat ini, atau `null` bila tidak dapat disimpan. Penulisannya dapat gagal, tetapi
 * tidak menggantung: jawaban dikirim setelah ditulis.
 */
export const openLocalExam = (participant: string, exam: string): Promise<LocalExam | null> =>
  withDb<LocalExam | null>(null, async (lib, name) => {
    const local = await lib.openExam(name, participant, exam);
    return {
      ...local,
      save: (answer) => inTime(local.save(answer)),
      queueSubmit: (key) => inTime(local.queueSubmit(key)),
      cancelSubmit: () => inTime(local.cancelSubmit()),
      queueReport: (report) => inTime(local.queueReport(report)),
      dropReport: (id) => inTime(local.dropReport(id)),
      clear: () => inTime(local.clear()),
    };
  });

/** Membuang ujian yang sudah berakhir; hasilnya ID ujian yang submit-nya masih menunggu. */
export const tidyLocalExams = (isOver: (exam: string) => boolean): Promise<string[]> =>
  withDb<string[]>([], (lib, name) => lib.tidyExams(name, isOver));

export const queueWarningAck = (ack: LocalAck): Promise<void> =>
  withDb(undefined, (lib, name) => lib.queueAck(name, ack));

export const dropWarningAck = (id: string): Promise<void> =>
  withDb(undefined, (lib, name) => lib.dropAck(name, id));

/** Konfirmasi teguran yang belum diterima server. */
export const pendingWarningAcks = (): Promise<LocalAck[]> =>
  withDb<LocalAck[]>([], (lib, name) => lib.pendingAcks(name));

/** Masih ada ujian yang dikerjakan di perangkat ini (FE §12: pembaruan aplikasi ditunda). */
export const hasLocalExam = (): Promise<boolean> =>
  withDb(false, async (lib, name) => (await lib.countExams(name)) > 0);
