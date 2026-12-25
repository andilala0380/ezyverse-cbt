// Pemilih pengguna dan izin untuk tab Kontrol Akses, serta label masa berlaku penugasan.
import { useTranslation } from "react-i18next";

import { useCan } from "@/shared/lib/authz";
import { Input } from "@/shared/ui/input";
import { SearchableSelect } from "@/shared/ui/searchable-select";

import { useAssignableUsers, usePermissionCatalog } from "../queries";

/** Pengguna dari data penugasan (`access:manage`) dan daftar staf (`users:view`) (Q-108 a). */
export function UserPicker({
  id,
  value,
  onChange,
  invalid,
  label,
}: {
  id: string;
  value: string | null;
  onChange: (userId: string | null) => void;
  invalid?: boolean;
  label?: string;
}) {
  const { t } = useTranslation();
  const assignments = useCan("access:manage");
  const staff = useCan("users:view");
  const users = useAssignableUsers({ assignments, staff });
  if (!assignments && !staff) {
    return <p className="text-sm text-muted-foreground">{t("access.users.unavailable")}</p>;
  }
  const options = (users.data ?? []).map((user) => ({
    value: user.id,
    label: user.name ? `${user.name} (${user.username})` : user.username,
  }));
  return (
    <SearchableSelect
      id={id}
      options={options}
      value={value}
      onChange={onChange}
      placeholder={users.isPending ? t("common.status.loading") : t("access.users.placeholder")}
      emptyText={t("access.users.empty")}
      invalid={invalid}
      label={label}
      className="w-full"
    />
  );
}

/**
 * Izin dari katalog (`GET /admin/access/permissions`, butuh `access:manage`); tanpa izin itu
 * kunci izin diketik langsung.
 */
export function PermissionPicker({
  id,
  value,
  onChange,
  invalid,
}: {
  id: string;
  value: string | null;
  onChange: (key: string | null) => void;
  invalid?: boolean;
}) {
  const { t } = useTranslation();
  const canList = useCan("access:manage");
  const catalog = usePermissionCatalog(canList);
  if (!canList) {
    return (
      <Input
        id={id}
        value={value ?? ""}
        onChange={(event) => onChange(event.target.value.trim() || null)}
        placeholder={t("access.permissions.type_key")}
        aria-invalid={invalid}
        autoComplete="off"
      />
    );
  }
  const options = (catalog.data ?? []).map((item) => ({ value: item.key, label: item.key }));
  return (
    <SearchableSelect
      id={id}
      options={options}
      value={value}
      onChange={onChange}
      placeholder={
        catalog.isPending ? t("common.status.loading") : t("access.permissions.placeholder")
      }
      emptyText={t("access.permissions.empty")}
      invalid={invalid}
      className="w-full"
    />
  );
}

/** Masa berlaku penugasan: tanggal mulai dan akhir, atau tanpa batas. */
export function ValidityLabel({ from, until }: { from: string; until?: string | null }) {
  const { t } = useTranslation();
  return (
    <span>
      {t("access.validity.range", {
        from: new Date(from),
        until: until ? new Date(until) : null,
        open: until ? "no" : "yes",
      })}
    </span>
  );
}
