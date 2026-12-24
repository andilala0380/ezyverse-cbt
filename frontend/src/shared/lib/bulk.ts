// Aksi massal di browser (Q-138 opsi a; FE §17): aksi per item dijalankan berurutan dan hasilnya
// berbentuk seperti aksi massal server (PRD 9): `processed` dan `skipped` beserta alasannya.
import { ApiError, errorMessage } from "@/shared/lib/api-client";

/** `reason` = kode galat server (BE §7.1); `message` = pesan untuk ditampilkan. */
export type Skipped = { id: string; reason: string; message: string };
export type BulkResult = { processed: string[]; skipped: Skipped[] };

export async function runEach(
  ids: readonly string[],
  action: (id: string) => Promise<unknown>,
): Promise<BulkResult> {
  const result: BulkResult = { processed: [], skipped: [] };
  for (const id of ids) {
    try {
      await action(id);
      result.processed.push(id);
    } catch (error) {
      result.skipped.push({
        id,
        reason: error instanceof ApiError ? error.code : "internal_error",
        message: errorMessage(error),
      });
    }
  }
  return result;
}
