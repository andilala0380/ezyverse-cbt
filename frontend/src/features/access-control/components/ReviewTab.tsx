// Tab Tinjauan Akses (PRD 3.7, F0-17): "Siapa bisa X" dan "Y bisa apa" yang simetris. Memilih
// pemegang di hasil "Siapa bisa X" membuka "Y bisa apa" untuk pengguna itu.
import { useMemo, useRef, useState, type RefObject } from "react";
import { useTranslation } from "react-i18next";

import { errorMessage } from "@/shared/lib/api-client";
import { useCursorPager } from "@/shared/lib/cursor";
import { Badge } from "@/shared/ui/badge";
import { Button } from "@/shared/ui/button";
import { DataTable, dataColumns } from "@/shared/ui/data-table";
import { Label } from "@/shared/ui/label";
import { Skeleton } from "@/shared/ui/skeleton";

import type { Holder, UserAccess, UserRef } from "../api";
import { useUserAccess, useWhoCan } from "../queries";
import { PermissionPicker, UserPicker, ValidityLabel } from "./pickers";
import { ScopeLabel } from "./scope";

type Assignment = UserAccess["assignments"][number];

function WhoCan({ onPickUser }: { onPickUser: (user: UserRef) => void }) {
  const { t } = useTranslation();
  const [key, setKey] = useState<string | null>(null);
  const pager = useCursorPager();
  const review = useWhoCan({ key, pageSize: pager.pageSize, cursor: pager.cursor });

  const columns = useMemo(() => {
    const col = dataColumns<Holder>();
    return col.columns([
      col.accessor((row) => row.user.username, {
        id: "user",
        header: () => t("access.fields.user"),
        cell: ({ row }) => (
          <Button
            variant="link"
            className="h-auto p-0"
            onClick={() => onPickUser(row.original.user)}
            aria-label={t("access.review.open_user", { user: row.original.user.username })}
          >
            {row.original.user.username}
          </Button>
        ),
      }),
      col.accessor((row) => row.assigned_role.name, {
        id: "role",
        header: () => t("access.review.assigned_role"),
      }),
      col.accessor("path", {
        header: () => t("access.review.path"),
        cell: ({ getValue }) => <span className="font-mono text-xs">{getValue().join(" → ")}</span>,
      }),
      col.accessor("scope", {
        header: () => t("access.fields.scope"),
        cell: ({ getValue }) => <ScopeLabel scope={getValue()} />,
      }),
      col.accessor("valid_from", {
        header: () => t("access.fields.validity"),
        cell: ({ row }) => (
          <ValidityLabel from={row.original.valid_from} until={row.original.valid_until} />
        ),
      }),
    ]);
  }, [t, onPickUser]);

  return (
    <section aria-labelledby="who-can-title" className="flex flex-col gap-3">
      <h2 id="who-can-title" className="text-title-sm font-semibold text-foreground">
        {t("access.review.who_can_title")}
      </h2>
      <div className="flex max-w-md flex-col gap-1.5">
        <Label htmlFor="who-can-permission">{t("access.fields.permission")}</Label>
        <PermissionPicker
          id="who-can-permission"
          value={key}
          onChange={(value) => {
            setKey(value);
            pager.reset();
          }}
        />
      </div>
      {key && review.data ? (
        <div className="flex flex-wrap items-center gap-2 text-sm">
          <Badge variant="outline">
            {t(`access.sensitivity.${review.data.permission.sensitivity}`)}
          </Badge>
          {review.data.policies.length ? (
            <>
              <span className="text-muted-foreground">{t("access.review.policies")}</span>
              {review.data.policies.map((policy) => (
                <Badge key={policy.id} variant="secondary" className="font-mono">
                  {t("access.review.policy_mode", {
                    id: policy.id,
                    mode: t(`access.policies.modes.${policy.mode}`),
                  })}
                </Badge>
              ))}
            </>
          ) : null}
        </div>
      ) : null}
      {key ? (
        <DataTable
          caption={t("access.review.who_can_caption", { permission: key })}
          columns={columns}
          data={review.data?.items ?? NO_HOLDERS}
          getRowId={(row) => `${row.user.id}:${row.assigned_role.id}:${row.valid_from}`}
          loading={review.isPending}
          error={review.error ? errorMessage(review.error) : null}
          onRetry={() => void review.refetch()}
          emptyText={t("access.review.who_can_empty")}
          pagination={{ pager, nextCursor: review.data?.next_cursor }}
        />
      ) : (
        <p className="text-sm text-muted-foreground">{t("access.review.pick_permission")}</p>
      )}
    </section>
  );
}

function WhatCan({
  userId,
  onUserChange,
  headingRef,
}: {
  userId: string | null;
  onUserChange: (id: string | null) => void;
  headingRef: RefObject<HTMLHeadingElement | null>;
}) {
  const { t } = useTranslation();
  const access = useUserAccess(userId);

  const columns = useMemo(() => {
    const col = dataColumns<Assignment>();
    return col.columns([
      col.accessor((row) => row.role.name, { id: "role", header: () => t("access.fields.role") }),
      col.accessor("scope", {
        header: () => t("access.fields.scope"),
        cell: ({ getValue }) => <ScopeLabel scope={getValue()} />,
      }),
      col.accessor("valid_from", {
        header: () => t("access.fields.validity"),
        cell: ({ row }) => (
          <ValidityLabel from={row.original.valid_from} until={row.original.valid_until} />
        ),
      }),
      col.accessor("permissions", {
        header: () => t("access.roles.permissions"),
        cell: ({ row }) => (
          <ul className="flex max-w-xl flex-wrap gap-1">
            {row.original.permissions.map((permission) => (
              <li key={permission.key}>
                <Badge variant="secondary" className="font-mono">
                  {permission.key}
                  {permission.source_role.id === row.original.role.id ? null : (
                    <span className="font-sans text-muted-foreground">
                      {t("access.review.inherited_from", { role: permission.source_role.name })}
                    </span>
                  )}
                </Badge>
              </li>
            ))}
          </ul>
        ),
      }),
    ]);
  }, [t]);

  return (
    <section aria-labelledby="what-can-title" className="flex flex-col gap-3">
      <h2
        id="what-can-title"
        ref={headingRef}
        tabIndex={-1}
        className="text-title-sm font-semibold text-foreground outline-none"
      >
        {t("access.review.what_can_title")}
      </h2>
      <div className="flex max-w-md flex-col gap-1.5">
        <Label htmlFor="what-can-user">{t("access.fields.user")}</Label>
        <UserPicker id="what-can-user" value={userId} onChange={onUserChange} />
      </div>
      {!userId ? (
        <p className="text-sm text-muted-foreground">{t("access.review.pick_user")}</p>
      ) : access.isPending ? (
        <Skeleton className="h-24 w-full" />
      ) : (
        <>
          {access.data ? (
            <p className="text-sm">
              {t("access.review.user_summary", {
                user: access.data.user.username,
                role: access.data.user.role,
                status: access.data.user.status,
              })}
            </p>
          ) : null}
          <DataTable
            caption={t("access.review.what_can_title")}
            columns={columns}
            data={access.data?.assignments ?? NO_ASSIGNMENTS}
            getRowId={(row) => row.id}
            loading={false}
            error={access.error ? errorMessage(access.error) : null}
            onRetry={() => void access.refetch()}
            emptyText={t("access.review.what_can_empty")}
          />
        </>
      )}
    </section>
  );
}

export function ReviewTab() {
  const [userId, setUserId] = useState<string | null>(null);
  const headingRef = useRef<HTMLHeadingElement | null>(null);
  const pickUser = useMemo(
    () => (user: UserRef) => {
      setUserId(user.id);
      // Fokus dipindah ke hasil "Y bisa apa" agar pengguna keyboard dan pembaca layar mengikutinya.
      requestAnimationFrame(() => headingRef.current?.focus());
    },
    [],
  );
  return (
    <div className="flex flex-col gap-8">
      <WhoCan onPickUser={pickUser} />
      <WhatCan userId={userId} onUserChange={setUserId} headingRef={headingRef} />
    </div>
  );
}

const NO_HOLDERS: Holder[] = [];
const NO_ASSIGNMENTS: Assignment[] = [];
