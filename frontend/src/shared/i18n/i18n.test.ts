import { describe, expect, it } from "vitest";

import openapi from "../../../../openapi.json";

import enCommon from "./en/common.json";
import enErrors from "./en/errors.json";
import idCommon from "./id/common.json";
import idErrors from "./id/errors.json";
import { i18n, normalizeLanguage } from "./index";

function keys(value: unknown, prefix = ""): string[] {
  if (typeof value !== "object" || value === null) return [prefix];
  return Object.entries(value).flatMap(([k, v]) => keys(v, prefix ? `${prefix}.${k}` : k));
}

describe("i18n", () => {
  it("errors.<code> ada untuk setiap kode galat OpenAPI di id dan en (FE §14)", () => {
    const codes = openapi.components.schemas.ErrorEnvelope.properties.code.enum;
    expect(Object.keys(idErrors).sort()).toEqual([...codes].sort());
    expect(Object.keys(enErrors).sort()).toEqual([...codes].sort());
  });

  it("common id dan en punya kunci yang sama", () => {
    expect(keys(enCommon).sort()).toEqual(keys(idCommon).sort());
  });

  it("kunci <namespace>.<area>.<item> dengan format ICU", async () => {
    await i18n.changeLanguage("en");
    expect(i18n.t("common.user_menu.version", { version: "2.0.0" })).toBe("Version 2.0.0");
    expect(i18n.t("errors.token_expired")).toBe(enErrors.token_expired);
    await i18n.changeLanguage("id");
    expect(i18n.t("errors.token_expired")).toBe(idErrors.token_expired);
  });

  it("bahasa tersimpan yang tidak dikenal (termasuk `no` dari v1.x) menjadi id", () => {
    expect(normalizeLanguage("no")).toBe("id");
    expect(normalizeLanguage(undefined)).toBe("id");
    expect(normalizeLanguage("en")).toBe("en");
  });
});
