// i18n (FE §14): `id` bawaan dan `en`, format ICU. Kunci berbentuk `<namespace>.<area>.<item>`;
// pemisah namespace sama dengan pemisah kunci (`.`), dan i18next mengenali bagian pertama sebagai
// namespace karena terdaftar di `ns`.
import i18next from "i18next";
import ICU from "i18next-icu";
import { initReactI18next } from "react-i18next";

import enAuth from "./en/auth.json";
import enCommon from "./en/common.json";
import enErrors from "./en/errors.json";
import idAuth from "./id/auth.json";
import idCommon from "./id/common.json";
import idErrors from "./id/errors.json";

export const LANGUAGES = ["id", "en"] as const;
export type Language = (typeof LANGUAGES)[number];

/** Nilai bahasa tersimpan yang tidak dikenal (termasuk `no` dari v1.x) menjadi `id`. */
export function normalizeLanguage(value: string | null | undefined): Language {
  return value === "en" ? "en" : "id";
}

export const i18n = i18next.createInstance();

void i18n
  .use(ICU)
  .use(initReactI18next)
  .init({
    resources: {
      id: { auth: idAuth, common: idCommon, errors: idErrors },
      en: { auth: enAuth, common: enCommon, errors: enErrors },
    },
    lng: "id",
    fallbackLng: "id",
    supportedLngs: LANGUAGES,
    ns: ["auth", "common", "errors"],
    defaultNS: "common",
    nsSeparator: ".",
    keySeparator: ".",
    interpolation: { escapeValue: false },
    returnNull: false,
  });

export function setLanguage(value: string | null | undefined): void {
  const lang = normalizeLanguage(value);
  if (i18n.language !== lang) void i18n.changeLanguage(lang);
  document.documentElement.lang = lang;
}
