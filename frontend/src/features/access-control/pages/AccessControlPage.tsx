// Halaman Kontrol Akses (FE §9, PRD 3.7): tab Peran, Penugasan, Batasan, Kebijakan untuk
// `access:manage`; Tinjauan Akses dan Simulasi juga untuk `access:review`. Tab aktif ada di URL.
import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { useSearchParams } from "react-router";

import { useCan } from "@/shared/lib/authz";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/shared/ui/tabs";

import { AssignmentsTab } from "../components/AssignmentsTab";
import { ConstraintsTab } from "../components/ConstraintsTab";
import { PoliciesTab } from "../components/PoliciesTab";
import { ReviewTab } from "../components/ReviewTab";
import { RolesTab } from "../components/RolesTab";
import { SimulationTab } from "../components/SimulationTab";

const MANAGE_TABS = ["roles", "assignments", "constraints", "policies"] as const;
const REVIEW_TABS = ["review", "simulation"] as const;
type Tab = (typeof MANAGE_TABS)[number] | (typeof REVIEW_TABS)[number];

const PANELS: Record<Tab, (timeZone: string | undefined) => ReactNode> = {
  roles: () => <RolesTab />,
  assignments: () => <AssignmentsTab />,
  constraints: () => <ConstraintsTab />,
  policies: (timeZone) => <PoliciesTab timeZone={timeZone} />,
  review: () => <ReviewTab />,
  simulation: () => <SimulationTab />,
};

export default function AccessControlPage({ timeZone }: { timeZone?: string }) {
  const { t } = useTranslation();
  const canManage = useCan("access:manage");
  const canReview = useCan(["access:manage", "access:review"]);
  const tabs: Tab[] = [...(canManage ? MANAGE_TABS : []), ...(canReview ? REVIEW_TABS : [])];
  const [params, setParams] = useSearchParams();
  const requested = params.get("tab");
  const active = tabs.find((tab) => tab === requested) ?? tabs[0];

  return (
    <section className="flex flex-col gap-4">
      <h1 className="text-title-lg font-semibold text-foreground">{t("access.title")}</h1>
      {active ? (
        <Tabs
          value={active}
          onValueChange={(value) => setParams({ tab: String(value) }, { replace: true })}
        >
          <TabsList variant="line" className="max-w-full flex-wrap justify-start">
            {tabs.map((tab) => (
              <TabsTrigger key={tab} value={tab}>
                {t(`access.tabs.${tab}`)}
              </TabsTrigger>
            ))}
          </TabsList>
          {tabs.map((tab) => (
            <TabsContent key={tab} value={tab} className="pt-4">
              {tab === active ? PANELS[tab](timeZone) : null}
            </TabsContent>
          ))}
        </Tabs>
      ) : null}
    </section>
  );
}
