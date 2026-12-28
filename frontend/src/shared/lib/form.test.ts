import { describe, expect, it, vi } from "vitest";
import { z } from "zod";

import { ApiError } from "./api-client";
import { applyServerErrors, zodResolver } from "./form";

const schema = z.object({ name: z.string().trim().min(1, "required"), slug: z.string() });

describe("pola form (FE §17)", () => {
  it("resolver zod: kode galat per field, nilai bersih bila sah", async () => {
    const resolve = zodResolver(schema);
    const options = { fields: {}, shouldUseNativeValidation: false };
    const bad = await resolve({ name: " ", slug: "a" }, undefined, options);
    expect(bad.errors).toEqual({ name: { type: "too_small", message: "required" } });
    const good = await resolve({ name: " SMA ", slug: "a" }, undefined, options);
    expect(good).toEqual({ values: { name: "SMA", slug: "a" }, errors: {} });
  });

  it("resolver zod: galat di dalam daftar mengikuti jalur field-nya", async () => {
    const rows = z.object({ rows: z.array(z.object({ name: z.string().min(1, "required") })) });
    const { errors } = await zodResolver(rows)({ rows: [{ name: "a" }, { name: "" }] }, undefined, {
      fields: {},
      shouldUseNativeValidation: false,
    });
    expect(errors.rows?.[0]).toBeUndefined();
    expect(errors.rows?.[1]?.name?.message).toBe("required");
  });

  it("galat 422 details.fields dipetakan ke field yang dikenal saja", () => {
    const setError = vi.fn();
    const error = new ApiError(422, {
      code: "validation_failed",
      message: "Data tidak valid.",
      details: {
        fields: [
          { field: "slug", code: "taken" },
          { field: "lain", code: "invalid" },
        ],
      },
    });
    expect(applyServerErrors(error, setError, ["name", "slug"])).toBe(true);
    expect(setError).toHaveBeenCalledExactlyOnceWith("slug", { type: "server", message: "taken" });

    const forbidden = new ApiError(403, { code: "forbidden", message: "Ditolak.", details: {} });
    expect(applyServerErrors(forbidden, setError, ["name"])).toBe(false);
  });
});
