// Teks fitur staf (FE §4, §14). Diimpor oleh area `/admin` dan `/platform` sebelum halamannya dimuat.
import enAccess from "./en/access.json";
import enExams from "./en/exams.json";
import enMaster from "./en/master.json";
import enMonitoring from "./en/monitoring.json";
import enNotices from "./en/notices.json";
import enQuestionBank from "./en/question_bank.json";
import enSettings from "./en/settings.json";
import enStaff from "./en/staff.json";
import enStudents from "./en/students.json";
import enTenants from "./en/tenants.json";
import enViolations from "./en/violations.json";
import idAccess from "./id/access.json";
import idExams from "./id/exams.json";
import idMaster from "./id/master.json";
import idMonitoring from "./id/monitoring.json";
import idNotices from "./id/notices.json";
import idQuestionBank from "./id/question_bank.json";
import idSettings from "./id/settings.json";
import idStaff from "./id/staff.json";
import idStudents from "./id/students.json";
import idTenants from "./id/tenants.json";
import idViolations from "./id/violations.json";
import { i18n, LANGUAGES } from "./index";

const RESOURCES = {
  en: {
    access: enAccess,
    exams: enExams,
    master: enMaster,
    monitoring: enMonitoring,
    notices: enNotices,
    question_bank: enQuestionBank,
    settings: enSettings,
    staff: enStaff,
    students: enStudents,
    tenants: enTenants,
    violations: enViolations,
  },
  id: {
    access: idAccess,
    exams: idExams,
    master: idMaster,
    monitoring: idMonitoring,
    notices: idNotices,
    question_bank: idQuestionBank,
    settings: idSettings,
    staff: idStaff,
    students: idStudents,
    tenants: idTenants,
    violations: idViolations,
  },
};

for (const lang of LANGUAGES) {
  for (const [namespace, texts] of Object.entries(RESOURCES[lang])) {
    i18n.addResourceBundle(lang, namespace, texts);
  }
}
