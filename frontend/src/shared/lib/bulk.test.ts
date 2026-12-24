import { describe, expect, it, vi } from "vitest";

import { ApiError } from "./api-client";
import { runEach } from "./bulk";

describe("aksi massal per item (PRD 9, Q-138)", () => {
  it("menjalankan berurutan; galat dicatat sebagai skipped beserta kode dan pesannya", async () => {
    const order: string[] = [];
    const action = vi.fn(async (id: string) => {
      order.push(id);
      if (id === "b") {
        throw new ApiError(422, {
          code: "validation_failed",
          message: "Tahun ajaran aktif tidak bisa dihapus.",
          details: {},
        });
      }
      if (id === "c") throw new Error("jaringan putus");
    });
    const result = await runEach(["a", "b", "c", "d"], action);
    expect(order).toEqual(["a", "b", "c", "d"]);
    expect(result.processed).toEqual(["a", "d"]);
    expect(result.skipped).toEqual([
      { id: "b", reason: "validation_failed", message: "Tahun ajaran aktif tidak bisa dihapus." },
      { id: "c", reason: "internal_error", message: expect.any(String) },
    ]);
  });
});
