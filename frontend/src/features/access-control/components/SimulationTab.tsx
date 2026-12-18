// Tab Simulasi (PRD 3.7, Q-082): "Apakah pengguna Y boleh X atas Z?" dijawab tanpa menjalankan
// aksinya. Sumber daya Z: tenant, atau pengguna lain.
import { useState } from "react";
import { useTranslation } from "react-i18next";

import { errorMessage } from "@/shared/lib/api-client";
import { Badge } from "@/shared/ui/badge";
import { Button } from "@/shared/ui/button";
import { Label } from "@/shared/ui/label";
import { OptionSelect } from "@/shared/ui/option-select";

import { useSimulate } from "../queries";
import { PermissionPicker, UserPicker } from "./pickers";

const RESOURCE_TYPES = ["tenant", "user"] as const;
type ResourceType = (typeof RESOURCE_TYPES)[number];

function asResourceType(value: string): ResourceType {
  return value === "user" ? "user" : "tenant";
}

export function SimulationTab() {
  const { t } = useTranslation();
  const [userId, setUserId] = useState<string | null>(null);
  const [permission, setPermission] = useState<string | null>(null);
  const [resourceType, setResourceType] = useState<ResourceType>("tenant");
  const [resourceId, setResourceId] = useState<string | null>(null);
  const [missing, setMissing] = useState(false);
  const run = useSimulate();

  const submit = () => {
    const incomplete = !userId || !permission || (resourceType === "user" && !resourceId);
    setMissing(incomplete);
    if (incomplete) return;
    run.mutate({
      user_id: userId,
      permission,
      resource: resourceType === "user" ? { type: "user", id: resourceId } : { type: "tenant" },
    });
  };

  const result = run.data;
  return (
    <div className="flex max-w-2xl flex-col gap-4">
      <p className="text-sm text-muted-foreground">{t("access.simulation.intro")}</p>
      <div className="flex flex-col gap-1.5">
        <Label htmlFor="simulate-user">{t("access.fields.user")}</Label>
        <UserPicker id="simulate-user" value={userId} onChange={setUserId} />
      </div>
      <div className="flex flex-col gap-1.5">
        <Label htmlFor="simulate-permission">{t("access.fields.permission")}</Label>
        <PermissionPicker id="simulate-permission" value={permission} onChange={setPermission} />
      </div>
      <div className="flex flex-col gap-1.5">
        <Label htmlFor="simulate-resource">{t("access.simulation.resource")}</Label>
        <OptionSelect
          id="simulate-resource"
          options={RESOURCE_TYPES.map((value) => ({
            value,
            label: t(`access.simulation.resource_types.${value}`),
          }))}
          value={resourceType}
          onChange={(value) => setResourceType(asResourceType(value))}
        />
      </div>
      {resourceType === "user" ? (
        <div className="flex flex-col gap-1.5">
          <Label htmlFor="simulate-target">{t("access.simulation.target_user")}</Label>
          <UserPicker id="simulate-target" value={resourceId} onChange={setResourceId} />
        </div>
      ) : null}
      {missing ? (
        <p role="alert" className="text-sm text-destructive">
          {t("access.simulation.incomplete")}
        </p>
      ) : null}
      <div>
        <Button onClick={submit} disabled={run.isPending}>
          {t("access.simulation.run")}
        </Button>
      </div>
      {run.error ? (
        <p role="alert" className="text-sm text-destructive">
          {errorMessage(run.error)}
        </p>
      ) : null}
      {result ? (
        <section
          aria-labelledby="simulation-result"
          role="status"
          className="flex flex-col gap-2 rounded-xl border border-border p-4"
        >
          <h2 id="simulation-result" className="text-title-sm font-semibold text-foreground">
            {t("access.simulation.result")}
          </h2>
          <div className="flex items-center gap-2">
            <Badge variant={result.decision === "allow" ? "default" : "destructive"}>
              {t(`access.simulation.decisions.${result.decision}`)}
            </Badge>
            <span className="text-sm">{t(`access.simulation.reasons.${result.reason}`)}</span>
          </div>
          <p className="text-sm text-muted-foreground">
            {result.rbac_granted
              ? t("access.simulation.rbac_granted")
              : t("access.simulation.rbac_not_granted")}
          </p>
          {result.policy_ids.length ? (
            <p className="text-sm">
              {t("access.simulation.policies", { ids: result.policy_ids.join(", ") })}
            </p>
          ) : null}
        </section>
      ) : null}
    </div>
  );
}
