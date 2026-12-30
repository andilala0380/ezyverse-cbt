// Panel *Siswa Login di Perangkat Lain* (PRD PRC-09, AUTH-04..06; Q-158): permintaan pindah perangkat
// dan reset login yang menunggu keputusan. Tidak tampil bila tidak ada permintaan atau tanpa izin.
import { useMutation } from "@tanstack/react-query";
import { lazy, Suspense, useId, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";

import { ApiError, errorMessage } from "@/shared/lib/api-client";
import { formatTime } from "@/shared/lib/datetime";
import { useClock, type ServerClock } from "@/shared/lib/server-clock";
import { useSession } from "@/shared/lib/session";
import { Badge } from "@/shared/ui/badge";
import { SelectAllButton, useSelection } from "@/shared/ui/bulk-select";
import { Button } from "@/shared/ui/button";
import { Checkbox } from "@/shared/ui/checkbox";
import { Input } from "@/shared/ui/input";
import { toast } from "@/shared/ui/toast";

import { decideDevices, type DeviceRequest } from "../api";
import { DEVICES_PERM, isStale, searchRequests } from "../devices";
import { useDeviceRequests } from "../queries";

const DecideDialog = lazy(() => import("./DecideDialog"));

/** Pencarian tampil tanpa *Pilih Banyak* bila daftarnya lebih panjang dari ini (v1.6). */
const SEARCH_FROM = 5;

/** Baris yang tombolnya difokuskan hilang setelah diputuskan; fokus pindah ke judul panel. */
function restoreFocus() {
  requestAnimationFrame(() => {
    if (document.activeElement !== document.body) return;
    (
      document.querySelector<HTMLElement>("[data-device-panel] h2") ??
      document.querySelector<HTMLElement>("[data-status-cards] [aria-pressed=true]")
    )?.focus();
  });
}

function Details({
  request,
  stale,
  timeZone,
}: {
  request: DeviceRequest;
  stale: boolean;
  timeZone: string | undefined;
}) {
  const { t, i18n } = useTranslation();
  const to = request.device_label || t("monitoring.devices.unknown_device");
  const from = request.previous_device_label;
  return (
    <span className="block min-w-0 flex-1">
      <span className="flex flex-wrap items-center gap-x-2 gap-y-1">
        <span className="font-medium break-words text-foreground">{request.student_name}</span>
        <Badge variant={request.kind === "login_reset" ? "secondary" : "default"}>
          {t(`monitoring.devices.kind.${request.kind}`)}
        </Badge>
        {stale ? <Badge variant="outline">{t("monitoring.devices.stale")}</Badge> : null}
      </span>
      <span className="block text-xs text-muted-foreground">
        {[request.class_name, formatTime(request.requested_at, timeZone, i18n.language)].join(
          " · ",
        )}
      </span>
      <span className="block text-sm break-words text-foreground">
        {from ? t("monitoring.devices.move", { from, to }) : t("monitoring.devices.enter", { to })}
        {request.ip ? (
          <span className="text-muted-foreground">
            {" "}
            {t("monitoring.devices.ip", { ip: request.ip })}
          </span>
        ) : null}
      </span>
    </span>
  );
}

function Requests({
  exam,
  requests,
  clock,
  timeZone,
  onSettled,
}: {
  exam: string;
  requests: readonly DeviceRequest[];
  clock: ServerClock;
  timeZone: string | undefined;
  onSettled: (ids: readonly string[]) => void;
}) {
  const { t } = useTranslation();
  const titleId = useId();
  const [query, setQuery] = useState("");
  const { active, selected, setMany, start, cancel } = useSelection();
  const [decision, setDecision] = useState<{
    approve: boolean;
    requests: DeviceRequest[];
    /** Terpilih tetapi menunggu terlalu lama, sehingga tidak ikut disetujui. */
    left: number;
  } | null>(null);
  const staleKey = useClock(clock, (now) =>
    requests
      .filter((row) => isStale(row, now))
      .map((row) => row.id)
      .join(" "),
  );
  const stale = useMemo(() => new Set(staleKey.split(" ")), [staleKey]);

  const allow = useMutation({
    mutationFn: ({ id }: DeviceRequest) =>
      decideDevices(exam, { request_ids: [id], approve: true, reason: null }, crypto.randomUUID()),
    onSuccess: ({ skipped }, { id, student_name: name }) => {
      onSettled([id]);
      restoreFocus();
      const reason = skipped[0]?.reason;
      const title = reason
        ? `${name}: ${t(`monitoring.devices.reason.${reason}`)}`
        : t("monitoring.devices.allowed", { name });
      toast.add({ title, type: reason ? "error" : "success" });
    },
    onError: (error) => toast.add({ title: errorMessage(error), type: "error" }),
  });

  const searchable = active || requests.length > SEARCH_FROM;
  const shown = searchable ? searchRequests(requests, query) : requests;
  const chosen = requests.filter((row) => selected.has(row.id));
  const approvable = chosen.filter((row) => !stale.has(row.id));

  return (
    <section
      data-device-panel=""
      aria-labelledby={titleId}
      className="flex flex-col gap-3 rounded-xl border-2 border-amber-300 bg-amber-50 p-3 sm:p-4 dark:border-amber-500/40 dark:bg-amber-500/10"
    >
      <div className="flex flex-wrap items-center justify-between gap-2">
        <h2 id={titleId} tabIndex={-1} className="font-semibold text-foreground outline-none">
          {t("monitoring.devices.title", { total: requests.length })}
        </h2>
        {!active && requests.length > 1 ? (
          <Button variant="outline" size="sm" onClick={start}>
            {t("common.bulk.open")}
          </Button>
        ) : null}
      </div>
      {searchable ? (
        <Input
          type="search"
          maxLength={100}
          aria-label={t("monitoring.devices.search")}
          placeholder={t("monitoring.devices.search")}
          value={query}
          onChange={(event) => setQuery(event.target.value)}
        />
      ) : null}
      {active ? (
        <div className="flex flex-wrap items-center gap-3">
          <SelectAllButton
            visibleIds={shown.filter((row) => !stale.has(row.id)).map((row) => row.id)}
            selected={selected}
            onChange={setMany}
          />
          <span className="text-sm text-muted-foreground" aria-live="polite">
            {t("monitoring.bulk.selected", { selected: chosen.length, total: requests.length })}
          </span>
          <div className="flex flex-wrap gap-2 sm:ml-auto">
            <Button variant="ghost" size="sm" onClick={cancel}>
              {t("common.actions.cancel")}
            </Button>
            <Button
              variant="destructive"
              size="sm"
              disabled={chosen.length === 0}
              onClick={() => setDecision({ approve: false, requests: chosen, left: 0 })}
            >
              {t("monitoring.devices.reject_selected", { total: chosen.length })}
            </Button>
            <Button
              size="sm"
              disabled={approvable.length === 0}
              onClick={() =>
                setDecision({
                  approve: true,
                  requests: approvable,
                  left: chosen.length - approvable.length,
                })
              }
            >
              {t("monitoring.devices.approve_selected", { total: approvable.length })}
            </Button>
          </div>
        </div>
      ) : null}
      {shown.length === 0 ? (
        <p className="py-3 text-center text-sm text-muted-foreground">
          {t("monitoring.devices.no_match")}
        </p>
      ) : (
        <ul aria-labelledby={titleId} className="flex max-h-112 flex-col gap-2 overflow-y-auto">
          {shown.map((request) => {
            const details = (
              <Details request={request} stale={stale.has(request.id)} timeZone={timeZone} />
            );
            const { id, student_name: name } = request;
            const busy = allow.isPending && allow.variables.id === id;
            return (
              <li key={id} className="rounded-lg border border-border bg-card p-3">
                {active ? (
                  <label className="flex items-center gap-3">
                    <Checkbox
                      checked={selected.has(id)}
                      onCheckedChange={(on) => setMany([id], on)}
                    />
                    {details}
                  </label>
                ) : (
                  <div className="flex flex-col gap-3 sm:flex-row sm:items-center">
                    {details}
                    <div className="flex gap-2">
                      <Button
                        variant="outline"
                        size="sm"
                        disabled={busy}
                        aria-label={t("monitoring.devices.reject_name", { name })}
                        onClick={() =>
                          setDecision({ approve: false, requests: [request], left: 0 })
                        }
                      >
                        {t("monitoring.devices.reject")}
                      </Button>
                      <Button
                        size="sm"
                        disabled={busy}
                        aria-label={t("monitoring.devices.allow_name", { name })}
                        onClick={() => allow.mutate(request)}
                      >
                        {t("monitoring.devices.allow")}
                      </Button>
                    </div>
                  </div>
                )}
              </li>
            );
          })}
        </ul>
      )}
      <p className="text-xs text-muted-foreground">{t("monitoring.devices.hint")}</p>
      {decision ? (
        <Suspense fallback={null}>
          <DecideDialog
            exam={exam}
            {...decision}
            onSettled={onSettled}
            onClose={(decided) => {
              setDecision(null);
              if (decided) cancel();
              restoreFocus();
            }}
          />
        </Suspense>
      ) : null}
    </section>
  );
}

export function DevicePanel({
  exam,
  clock,
  timeZone,
}: {
  exam: string;
  clock: ServerClock;
  timeZone: string | undefined;
}) {
  const { t } = useTranslation();
  const allowed = useSession((session) => session.permissions?.has(DEVICES_PERM) ?? false);
  const { data, error, refetch, settle } = useDeviceRequests(exam, allowed);
  if (!allowed) return null;
  if (!data) {
    // Penugasan yang tidak mencakup seluruh ujian ditolak server (ADR-0022).
    if (!error || (error instanceof ApiError && error.status === 403)) return null;
    return (
      <div role="alert" className="flex flex-wrap items-center gap-3 text-sm text-destructive">
        {t("monitoring.devices.load_failed", { message: errorMessage(error) })}
        <Button variant="outline" size="sm" onClick={() => void refetch()}>
          {t("common.actions.retry")}
        </Button>
      </div>
    );
  }
  if (data.length === 0) return null;
  return (
    <Requests exam={exam} requests={data} clock={clock} timeZone={timeZone} onSettled={settle} />
  );
}
