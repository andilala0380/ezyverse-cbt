// Nama dan foto siswa (PRD STU-03; Q-149 a). Tanpa foto, atau bila foto gagal dimuat: inisial.
import { useState } from "react";
import { useTranslation } from "react-i18next";

import type { PaperStudent } from "../api";

/** Huruf pertama dari dua kata pertama: "Budi Santoso Putra" → "BS". */
export function initials(name: string): string {
  return name
    .split(/\s+/)
    .filter(Boolean)
    .slice(0, 2)
    .map((word) => (Array.from(word)[0] ?? "").toUpperCase())
    .join("");
}

export function StudentBadge({ student }: { student: PaperStudent }) {
  const { t } = useTranslation();
  const [failed, setFailed] = useState(false);
  return (
    <div className="flex min-w-0 items-center gap-2">
      <span className="hidden max-w-48 truncate text-sm font-medium md:inline">{student.name}</span>
      {student.photo_url && !failed ? (
        <img
          src={student.photo_url}
          alt={t("student_exams.work.photo", { name: student.name })}
          width={40}
          height={40}
          onError={() => setFailed(true)}
          className="size-10 shrink-0 rounded-full border border-border object-cover"
        />
      ) : (
        <span
          role="img"
          aria-label={student.name}
          className="flex size-10 shrink-0 items-center justify-center rounded-full bg-primary text-sm font-semibold text-primary-foreground"
        >
          {initials(student.name)}
        </span>
      )}
    </div>
  );
}
