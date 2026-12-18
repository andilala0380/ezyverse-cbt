// Tab Batasan (PRD 3.4, Q-097): batasan SoD (SSD/DSD) dan kardinalitas peran. Hanya dibaca.
import { useMemo } from "react";
import { useTranslation } from "react-i18next";

import { errorMessage } from "@/shared/lib/api-client";
import { Badge } from "@/shared/ui/badge";
import { DataTable, dataColumns } from "@/shared/ui/data-table";

import type { Constraints } from "../api";
import { useConstraints } from "../queries";

type Sod = Constraints["sod"][number];
type Cardinality = Constraints["cardinality"][number];

export function ConstraintsTab() {
  const { t } = useTranslation();
  const constraints = useConstraints();
  const error = constraints.error ? errorMessage(constraints.error) : null;
  const retry = () => void constraints.refetch();

  const sodColumns = useMemo(() => {
    const col = dataColumns<Sod>();
    return col.columns([
      col.accessor("constraint", {
        header: () => t("access.constraints.name"),
        cell: ({ getValue }) => <span className="font-mono">{getValue()}</span>,
      }),
      col.accessor("kind", {
        header: () => t("access.constraints.kind"),
        cell: ({ getValue }) => t(`access.constraints.kinds.${getValue()}`),
      }),
      col.accessor("roles", {
        header: () => t("access.constraints.roles"),
        cell: ({ getValue }) =>
          getValue()
            .map((role) => role.name)
            .join(", "),
      }),
      col.accessor("max_count", { header: () => t("access.constraints.max_count") }),
      col.accessor("enabled", {
        header: () => t("access.constraints.state"),
        cell: ({ row }) => (
          <div className="flex gap-1">
            <Badge variant={row.original.enabled ? "default" : "outline"}>
              {row.original.enabled ? t("access.constraints.on") : t("access.constraints.off")}
            </Badge>
            {row.original.is_system ? (
              <Badge variant="outline">{t("access.roles.system")}</Badge>
            ) : null}
          </div>
        ),
      }),
    ]);
  }, [t]);

  const cardinalityColumns = useMemo(() => {
    const col = dataColumns<Cardinality>();
    return col.columns([
      col.accessor((row) => row.role.name, { id: "role", header: () => t("access.fields.role") }),
      col.accessor("min_active", { header: () => t("access.constraints.min_active") }),
      col.accessor("max_active", {
        header: () => t("access.constraints.max_active"),
        cell: ({ getValue }) => getValue() ?? t("access.constraints.unlimited"),
      }),
      col.accessor("active_count", { header: () => t("access.constraints.active_count") }),
    ]);
  }, [t]);

  return (
    <div className="flex flex-col gap-6">
      <section className="flex flex-col gap-3">
        <h2 className="text-title-sm font-semibold text-foreground">
          {t("access.constraints.sod_title")}
        </h2>
        <DataTable
          caption={t("access.constraints.sod_title")}
          columns={sodColumns}
          data={constraints.data?.sod ?? NO_SOD}
          getRowId={(row) => row.id}
          loading={constraints.isPending}
          error={error}
          onRetry={retry}
          emptyText={t("access.constraints.empty")}
        />
      </section>
      <section className="flex flex-col gap-3">
        <h2 className="text-title-sm font-semibold text-foreground">
          {t("access.constraints.cardinality_title")}
        </h2>
        <DataTable
          caption={t("access.constraints.cardinality_title")}
          columns={cardinalityColumns}
          data={constraints.data?.cardinality ?? NO_CARDINALITY}
          getRowId={(row) => row.role.id}
          loading={constraints.isPending}
          error={error}
          onRetry={retry}
          emptyText={t("access.constraints.empty")}
        />
      </section>
    </div>
  );
}

const NO_SOD: Sod[] = [];
const NO_CARDINALITY: Cardinality[] = [];
