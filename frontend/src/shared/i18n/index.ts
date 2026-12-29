// i18n (FE §14): `id` bawaan dan `en`, format ICU. Kunci berbentuk `<namespace>.<area>.<item>`;
// pemisah namespace sama dengan pemisah kunci (`.`), dan i18next mengenali bagian pertama sebagai
// namespace karena terdaftar di `ns`.
import i18next from "i18next";
import ICU from "i18next-icu";
import { initReactI18next } from "react-i18next";

import enAccess from "./en/access.json";
import enAuth from "./en/auth.json";
import enCommon from "./en/common.json";
import enErrors from "./en/errors.json";
import enExams from "./en/exams.json";
import enMaster from "./en/master.json";
import enMonitoring from "./en/monitoring.json";
import enQuestionBank from "./en/question_bank.json";
import enStaff from "./en/staff.json";
import enStudentExams from "./en/student_exams.json";
import enStudents from "./en/students.json";
import enTenants from "./en/tenants.json";
import idAccess from "./id/access.json";
import idAuth from "./id/auth.json";
import idCommon from "./id/common.json";
import idErrors from "./id/errors.json";
import idExams from "./id/exams.json";
import idMaster from "./id/master.json";
import idMonitoring from "./id/monitoring.json";
import idQuestionBank from "./id/question_bank.json";
import idStaff from "./id/staff.json";
import idStudentExams from "./id/student_exams.json";
import idStudents from "./id/students.json";
import idTenants from "./id/tenants.json";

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
      id: {
        access: idAccess,
        auth: idAuth,
        common: idCommon,
        errors: idErrors,
        exams: idExams,
        master: idMaster,
        monitoring: idMonitoring,
        question_bank: idQuestionBank,
        staff: idStaff,
        student_exams: idStudentExams,
        students: idStudents,
        tenants: idTenants,
      },
      en: {
        access: enAccess,
        auth: enAuth,
        common: enCommon,
        errors: enErrors,
        exams: enExams,
        master: enMaster,
        monitoring: enMonitoring,
        question_bank: enQuestionBank,
        staff: enStaff,
        student_exams: enStudentExams,
        students: enStudents,
        tenants: enTenants,
      },
    },
    lng: "id",
    fallbackLng: "id",
    supportedLngs: LANGUAGES,
    ns: [
      "access",
      "auth",
      "common",
      "errors",
      "exams",
      "master",
      "monitoring",
      "question_bank",
      "staff",
      "student_exams",
      "students",
      "tenants",
    ],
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
