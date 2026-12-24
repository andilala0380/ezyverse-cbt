// Halaman Data Master (PRD 6.3, MST-10; Q-138 opsi a): enam tab — tahun ajaran, kelas, mapel,
// jenis ujian, sesi, dan ruang. Tab aktif ada di URL (`?tab=`). Akses halaman: `master:view`.
import { useMemo, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { useSearchParams } from "react-router";

import { Badge } from "@/shared/ui/badge";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/shared/ui/tabs";

import { MasterTab } from "../components/MasterTab";
import {
  academicYearEntity,
  classEntity,
  examTypeEntity,
  MASTER_TABS,
  roomEntity,
  sessionSlotEntity,
  subjectEntity,
  type MasterTabKey,
} from "../entities";

export default function MasterDataPage() {
  const { t } = useTranslation();
  const [params, setParams] = useSearchParams();
  const requested = params.get("tab");
  const active = MASTER_TABS.find((tab) => tab === requested) ?? MASTER_TABS[0];

  const years = useMemo(
    () =>
      academicYearEntity(
        (value) => t("common.format.date", { value: new Date(`${value}T00:00:00`) }),
        <Badge>{t("master.active")}</Badge>,
      ),
    [t],
  );
  const panels: Record<MasterTabKey, () => ReactNode> = {
    academic_years: () => <MasterTab entity={years} />,
    classes: () => <MasterTab entity={classEntity} />,
    subjects: () => <MasterTab entity={subjectEntity} />,
    exam_types: () => <MasterTab entity={examTypeEntity} />,
    session_slots: () => <MasterTab entity={sessionSlotEntity} />,
    rooms: () => <MasterTab entity={roomEntity} />,
  };

  return (
    <section className="flex flex-col gap-4">
      <h1 className="text-title-lg font-semibold text-foreground">{t("master.title")}</h1>
      <Tabs
        value={active}
        onValueChange={(value) => setParams({ tab: String(value) }, { replace: true })}
      >
        <TabsList variant="line" className="max-w-full flex-wrap justify-start">
          {MASTER_TABS.map((tab) => (
            <TabsTrigger key={tab} value={tab}>
              {t(`master.tabs.${tab}`)}
            </TabsTrigger>
          ))}
        </TabsList>
        {MASTER_TABS.map((tab) => (
          <TabsContent key={tab} value={tab} className="pt-4">
            {tab === active ? panels[tab]() : null}
          </TabsContent>
        ))}
      </Tabs>
    </section>
  );
}
