// Tombol tindakan untuk banyak siswa (PRD PRC-04, PRC-05, PRC-07). Hanya yang diizinkan dan berguna.
import { useTranslation } from "react-i18next";

import { Button } from "@/shared/ui/button";

import type { Action } from "../actions";
import type { BulkAction } from "../bulk";
import type { Status } from "../roster";

export type BulkChoice = BulkAction | "extend_time";

export function BulkActions({
  allowed,
  blocked,
  status,
  wholeExam,
  onChoose,
}: {
  allowed: readonly Action[];
  /** Peserta yang diblokir di daftar. */
  blocked: number;
  /** Kartu yang dipilih: Paksa Kumpul massal ada di *Sedang Ujian*. */
  status: Status | null;
  /** *Tambah Waktu Semua* mengubah seluruh ujian, jadi hanya bagi yang mencakup semuanya. */
  wholeExam: boolean;
  onChoose: (choice: BulkChoice) => void;
}) {
  const { t } = useTranslation();
  const choices: { name: BulkChoice; label: string; shown: boolean }[] = [
    { name: "extend_time", label: t("monitoring.bulk.extend_time.open"), shown: wholeExam },
    {
      name: "unblock",
      label: t("monitoring.bulk.unblock.open", { total: blocked }),
      shown: blocked > 0,
    },
    {
      name: "force_submit",
      label: t("monitoring.bulk.force_submit.open"),
      shown: status === "berlangsung",
    },
  ];
  const usable = choices.filter(({ name, shown }) => shown && allowed.includes(name));
  if (usable.length === 0) return null;
  return (
    <div role="group" aria-label={t("monitoring.bulk.label")} className="flex flex-wrap gap-2">
      {usable.map(({ name, label }) => (
        <Button
          key={name}
          variant={name === "force_submit" ? "destructive" : "outline"}
          data-bulk={name}
          onClick={() => onChoose(name)}
        >
          {label}
        </Button>
      ))}
    </div>
  );
}
