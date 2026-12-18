// Daftar tenant di konsol platform (PLT-01, PLT-04): filter status, buat, ubah, ubah status, dan
// impersonasi. Peran platform diperiksa server (Q-100); 403 ditampilkan dengan pesan server.
import { useMemo, useState } from "react";
import { useTranslation } from "react-i18next";

import { errorMessage } from "@/shared/lib/api-client";
import { useCursorPager } from "@/shared/lib/cursor";
import { Badge } from "@/shared/ui/badge";
import { Button } from "@/shared/ui/button";
import { DataTable, dataColumns } from "@/shared/ui/data-table";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from "@/shared/ui/dropdown-menu";
import { HorizontalDotsIcon } from "@/shared/ui/icons";
import { OptionSelect } from "@/shared/ui/option-select";

import type { CreatedTenant, Plan, Tenant } from "../api";
import { FirstAdminDialog } from "../components/FirstAdminDialog";
import { ImpersonateDialog } from "../components/ImpersonateDialog";
import { StatusChangeDialog } from "../components/StatusChangeDialog";
import { CreateTenantDialog, EditTenantDialog } from "../components/TenantFormDialog";
import { usePlans, useTenants } from "../queries";
import { isTenantStatus, NEXT_STATUSES, TENANT_STATUSES, type TenantStatus } from "../schema";

const ALL = "all";

type Action =
  | { kind: "create" }
  | { kind: "created"; created: CreatedTenant }
  | { kind: "edit"; tenant: Tenant }
  | { kind: "status"; tenant: Tenant; next: TenantStatus }
  | { kind: "impersonate"; tenant: Tenant };

const actions = {
  create: (): Action => ({ kind: "create" }),
  created: (created: CreatedTenant): Action => ({ kind: "created", created }),
  edit: (tenant: Tenant): Action => ({ kind: "edit", tenant }),
  status: (tenant: Tenant, next: TenantStatus): Action => ({ kind: "status", tenant, next }),
  impersonate: (tenant: Tenant): Action => ({ kind: "impersonate", tenant }),
};

function statusVariant(status: string) {
  if (status === "active") return "default" as const;
  if (status === "suspended" || status === "terminated") return "destructive" as const;
  return "secondary" as const;
}

function RowActions({ tenant, onAction }: { tenant: Tenant; onAction: (a: Action) => void }) {
  const { t } = useTranslation();
  const next = isTenantStatus(tenant.status) ? NEXT_STATUSES[tenant.status] : [];
  return (
    <DropdownMenu>
      <DropdownMenuTrigger
        render={<Button variant="ghost" size="icon-sm" />}
        aria-label={t("tenants.actions.open", { name: tenant.name })}
      >
        <HorizontalDotsIcon aria-hidden="true" />
      </DropdownMenuTrigger>
      <DropdownMenuContent align="end">
        <DropdownMenuItem onClick={() => onAction(actions.edit(tenant))}>
          {t("tenants.actions.edit")}
        </DropdownMenuItem>
        <DropdownMenuItem
          disabled={!tenant.default_host}
          onClick={() => onAction(actions.impersonate(tenant))}
        >
          {t("tenants.actions.impersonate")}
        </DropdownMenuItem>
        {next.length ? <DropdownMenuSeparator /> : null}
        {next.map((status) => (
          <DropdownMenuItem
            key={status}
            variant={status === "terminated" ? "destructive" : "default"}
            onClick={() => onAction(actions.status(tenant, status))}
          >
            {t(`tenants.status_change.${status}.action`)}
          </DropdownMenuItem>
        ))}
      </DropdownMenuContent>
    </DropdownMenu>
  );
}

function useColumns(plans: readonly Plan[], onAction: (action: Action) => void) {
  const { t } = useTranslation();
  return useMemo(() => {
    const planName = new Map(plans.map((plan) => [plan.id, plan.name]));
    const col = dataColumns<Tenant>();
    return col.columns([
      col.accessor("name", {
        header: () => t("tenants.fields.name"),
        cell: ({ row }) => (
          <div className="flex flex-col">
            <span className="font-medium text-foreground">{row.original.name}</span>
            <span className="text-xs text-muted-foreground">
              {row.original.default_host ?? row.original.slug}
            </span>
          </div>
        ),
      }),
      col.accessor("npsn", { header: () => t("tenants.fields.npsn") }),
      col.accessor("education_level", {
        header: () => t("tenants.fields.education_level"),
        cell: ({ getValue }) => t(`tenants.education_level.${getValue()}`),
      }),
      col.accessor("plan_id", {
        header: () => t("tenants.fields.plan"),
        cell: ({ getValue }) => planName.get(getValue()) ?? "–",
      }),
      col.accessor("status", {
        header: () => t("tenants.fields.status"),
        cell: ({ getValue }) => (
          <Badge variant={statusVariant(getValue())}>{t(`tenants.status.${getValue()}`)}</Badge>
        ),
      }),
      col.accessor("created_at", {
        header: () => t("tenants.fields.created_at"),
        cell: ({ getValue }) => t("common.format.date", { value: new Date(getValue()) }),
      }),
      col.display({
        id: "actions",
        header: () => <span className="sr-only">{t("tenants.actions.column")}</span>,
        cell: ({ row }) => <RowActions tenant={row.original} onAction={onAction} />,
      }),
    ]);
  }, [plans, onAction, t]);
}

export default function TenantsPage() {
  const { t } = useTranslation();
  const [status, setStatus] = useState<string>(ALL);
  const pager = useCursorPager();
  const plans = usePlans();
  const tenants = useTenants({
    status: status === ALL ? null : status,
    pageSize: pager.pageSize,
    cursor: pager.cursor,
  });
  const [action, setAction] = useState<Action | null>(null);
  const columns = useColumns(plans.data ?? NO_PLANS, setAction);
  const close = () => setAction(null);

  const statusOptions = [
    { value: ALL, label: t("tenants.filter.all") },
    ...TENANT_STATUSES.map((value) => ({ value, label: t(`tenants.status.${value}`) })),
  ];

  return (
    <section className="flex flex-col gap-4">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <h1 className="text-title-lg font-semibold text-foreground">{t("tenants.title")}</h1>
        <Button onClick={() => setAction(actions.create())}>{t("tenants.create.open")}</Button>
      </div>
      <div className="flex items-center gap-2">
        <OptionSelect
          label={t("tenants.filter.status")}
          options={statusOptions}
          value={status}
          onChange={(value) => {
            setStatus(value);
            pager.reset();
          }}
        />
      </div>
      <DataTable
        caption={t("tenants.title")}
        columns={columns}
        data={tenants.data?.items ?? NO_TENANTS}
        getRowId={(tenant) => tenant.id}
        loading={tenants.isPending}
        error={tenants.error ? errorMessage(tenants.error) : null}
        onRetry={() => void tenants.refetch()}
        emptyText={t("tenants.empty")}
        pagination={{ pager, nextCursor: tenants.data?.next_cursor }}
      />

      {action?.kind === "create" ? (
        <CreateTenantDialog
          open
          plans={plans.data ?? NO_PLANS}
          onClose={close}
          onCreated={(created) => setAction(actions.created(created))}
        />
      ) : null}
      {action?.kind === "created" ? (
        <FirstAdminDialog created={action.created} onClose={close} />
      ) : null}
      {action?.kind === "edit" ? (
        <EditTenantDialog tenant={action.tenant} plans={plans.data ?? NO_PLANS} onClose={close} />
      ) : null}
      {action?.kind === "status" ? (
        <StatusChangeDialog tenant={action.tenant} next={action.next} onClose={close} />
      ) : null}
      {action?.kind === "impersonate" ? (
        <ImpersonateDialog tenant={action.tenant} onClose={close} />
      ) : null}
    </section>
  );
}

const NO_PLANS: Plan[] = [];
const NO_TENANTS: Tenant[] = [];
