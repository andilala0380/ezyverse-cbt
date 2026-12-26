// Aksi massal di browser (Q-138 opsi a; FE §17): aksi per item dijalankan berurutan dan hasilnya
// berbentuk seperti aksi massal server (PRD 9): `processed` dan `skipped` beserta alasannya.
import { ApiError, errorMessage, type ErrorCode } from "@/shared/lib/api-client";

/** `reason` = kode galat server (BE §7.1); `message` = pesan untuk ditampilkan. */
export type Skipped = { id: string; reason: string; message: string };
export type BulkResult = { processed: string[]; skipped: Skipped[] };

/** Item dilewati dengan pesan sendiri, mis. akun yang tidak boleh atau ternyata tidak berubah. */
export class SkipItem extends Error {
  readonly reason: ErrorCode;

  constructor(reason: ErrorCode, message: string) {
    super(message);
    this.name = "SkipItem";
    this.reason = reason;
  }
}

/** Pesan kegagalan satu aksi, tunggal maupun massal. */
export function failureMessage(error: unknown): string {
  return error instanceof SkipItem ? error.message : errorMessage(error);
}

function reasonOf(error: unknown): string {
  if (error instanceof SkipItem) return error.reason;
  return error instanceof ApiError ? error.code : "internal_error";
}

export async function runEach(
  ids: readonly string[],
  action: (id: string) => Promise<unknown>,
  onProgress?: (done: number) => void,
): Promise<BulkResult> {
  const result: BulkResult = { processed: [], skipped: [] };
  for (const [index, id] of ids.entries()) {
    try {
      await action(id);
      result.processed.push(id);
    } catch (error) {
      result.skipped.push({ id, reason: reasonOf(error), message: failureMessage(error) });
    }
    onProgress?.(index + 1);
  }
  return result;
}
