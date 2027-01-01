// Halaman Live Monitoring (PRD PRC-01..08, 7.4; FE §10.4; ADR-0025): kartu status, saringan kelas,
// pencarian, serta tampilan kartu dan tabel, diperbarui event tanpa muat ulang.
import { lazy, Suspense, useCallback, useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { Link, useParams } from "react-router";

import { ApiError, errorMessage } from "@/shared/lib/api-client";
import { useCan } from "@/shared/lib/authz";
import { pageLocally, useCursorPager } from "@/shared/lib/cursor";
import { useSession } from "@/shared/lib/session";
import { Button, buttonVariants } from "@/shared/ui/button";
import { Pager } from "@/shared/ui/data-table";
import { LayoutGridIcon, TableIcon } from "@/shared/ui/icons";
import { Input } from "@/shared/ui/input";
import { RealtimeStatus } from "@/shared/ui/realtime-status";
import { SearchableSelect } from "@/shared/ui/searchable-select";
import { Skeleton } from "@/shared/ui/skeleton";

import { permitted, type Action } from "../actions";
import type { Participant } from "../api";
import { BulkActions, type BulkChoice } from "../components/BulkActions";
import { DevicePanel } from "../components/DevicePanel";
import { ParticipantCards } from "../components/ParticipantCards";
import { ParticipantTable } from "../components/ParticipantTable";
import { StatusCards } from "../components/StatusCards";
import { useExamTitle, useRoster } from "../queries";
import { classOptions, select, type Filters, type Roster } from "../roster";

// Dimuat saat dialog pertama kali dibuka.
const AnswersDialog = lazy(() => import("../components/AnswersDialog"));
const ActionDialog = lazy(() => import("../components/ActionDialog"));
const BulkDialog = lazy(() => import("../components/BulkDialog"));
const ExtendAllDialog = lazy(() =>
  import("../components/ActionDialog").then((module) => ({ default: module.ExtendAllDialog })),
);

const NO_FILTERS: Filters = { status: null, classId: null, search: "" };
const VIEWS = ["cards", "table"] as const;
type View = (typeof VIEWS)[number];

/** Akses dicabut atau ujian dihapus; galat lain bersifat sementara dan daftar terakhir tetap tampil. */
function isFinal(error: unknown): boolean {
  return error instanceof ApiError && (error.status === 403 || error.status === 404);
}

function ViewToggle({ view, onChange }: { view: View; onChange: (view: View) => void }) {
  const { t } = useTranslation();
  return (
    <div role="group" aria-label={t("monitoring.view.label")} className="flex gap-1 sm:ml-auto">
      {VIEWS.map((name) => (
        <Button
          key={name}
          variant={view === name ? "default" : "outline"}
          size="icon"
          aria-pressed={view === name}
          aria-label={t(`monitoring.view.${name}`)}
          onClick={() => onChange(name)}
        >
          {name === "cards" ? (
            <LayoutGridIcon aria-hidden="true" />
          ) : (
            <TableIcon aria-hidden="true" />
          )}
        </Button>
      ))}
    </div>
  );
}

function Participants({
  exam,
  roster,
  reload,
  timeZone,
}: {
  exam: string;
  roster: Roster;
  reload: () => void;
  timeZone: string | undefined;
}) {
  const { t } = useTranslation();
  const [filters, setFilters] = useState(NO_FILTERS);
  const [view, setView] = useState<View>("cards");
  const [reviewed, setReviewed] = useState<Participant | null>(null);
  const closeReview = useCallback(() => setReviewed(null), []);
  const permissions = useSession((session) => session.permissions);
  const allowed = useMemo(() => permitted(permissions), [permissions]);
  const [acting, setActing] = useState<{ participant: Participant; action: Action } | null>(null);
  const act = useCallback(
    (participant: Participant, action: Action) => setActing({ participant, action }),
    [],
  );
  const closeAction = () => {
    setActing(null);
    // Menunya terpasang ulang bila peserta pindah status, jadi dicari lagi, bukan disimpan.
    const student = acting?.participant.student_id;
    requestAnimationFrame(() =>
      document.querySelector<HTMLElement>(`[data-actions-of="${student}"]`)?.focus(),
    );
  };
  const [bulk, setBulk] = useState<BulkChoice | null>(null);
  const closeBulk = () => {
    setBulk(null);
    // *Buka Semua Blokir* hilang bila tidak ada lagi yang diblokir; fokus ke kartu yang dipilih.
    requestAnimationFrame(() =>
      (
        document.querySelector<HTMLElement>(`[data-bulk="${bulk}"]`) ??
        document.querySelector<HTMLElement>("[data-status-cards] [aria-pressed=true]")
      )?.focus(),
    );
  };
  const pager = useCursorPager();
  const { rows, summary } = select(roster.participants, filters);
  const page = pageLocally(rows, pager);

  // Halaman yang menjadi kosong (peserta pindah status) kembali ke awal.
  const emptyPage = page.rows.length === 0 && pager.canPrev;
  const { reset } = pager;
  useEffect(() => {
    if (emptyPage) reset();
  }, [emptyPage, reset]);

  const filter = (next: Partial<Filters>) => {
    setFilters((current) => ({ ...current, ...next }));
    reset();
  };
  const shared = {
    participants: page.rows,
    limit: roster.strikeLimit,
    clock: roster.clock,
    onReview: setReviewed,
    allowed,
    onAction: act,
  };
  const pagination = { pager, nextCursor: page.nextCursor };

  return (
    <>
      {roster.presenceAvailable ? null : (
        <p role="status" className="rounded-xl border border-border bg-muted p-3 text-sm">
          {t("monitoring.presence_unknown")}
        </p>
      )}
      <DevicePanel exam={exam} clock={roster.clock} timeZone={timeZone} />
      <StatusCards
        summary={summary}
        selected={filters.status}
        onSelect={(status) => filter({ status })}
      />
      <BulkActions
        allowed={allowed}
        blocked={roster.participants.filter((row) => row.status === "diblokir").length}
        status={filters.status}
        wholeExam={roster.wholeExam}
        onChoose={setBulk}
      />
      <div className="flex flex-wrap items-center gap-3">
        <Input
          type="search"
          className="w-full sm:w-72"
          maxLength={100}
          aria-label={t("monitoring.search")}
          placeholder={t("monitoring.search")}
          value={filters.search}
          onChange={(event) => filter({ search: event.target.value })}
        />
        <SearchableSelect
          options={classOptions(roster.participants)}
          value={filters.classId}
          onChange={(classId) => filter({ classId })}
          label={t("monitoring.filter_class")}
          placeholder={t("monitoring.all_classes")}
          emptyText={t("monitoring.no_classes")}
          clearable
          className="w-full sm:w-44"
        />
        <ViewToggle view={view} onChange={setView} />
      </div>
      {rows.length === 0 ? (
        <p className="rounded-xl border border-dashed border-border py-10 text-center text-muted-foreground">
          {roster.participants.length === 0 ? t("monitoring.empty") : t("monitoring.empty_search")}
        </p>
      ) : view === "cards" ? (
        <>
          <ParticipantCards {...shared} />
          <Pager {...pagination} />
        </>
      ) : (
        <ParticipantTable {...shared} pagination={pagination} />
      )}
      {reviewed?.participant_id ? (
        <Suspense fallback={null}>
          <AnswersDialog
            exam={exam}
            participantId={reviewed.participant_id}
            name={reviewed.name}
            place={reviewed.class_name}
            onClosed={closeReview}
          />
        </Suspense>
      ) : null}
      {acting?.participant.participant_id ? (
        <Suspense fallback={null}>
          <ActionDialog
            action={acting.action}
            target={{
              exam,
              id: acting.participant.participant_id,
              name: acting.participant.name,
            }}
            presets={roster.warningPresets}
            onClose={closeAction}
            onChanged={reload}
          />
        </Suspense>
      ) : null}
      {bulk ? (
        <Suspense fallback={null}>
          {bulk === "extend_time" ? (
            <ExtendAllDialog
              exam={exam}
              participants={roster.participants}
              onClose={closeBulk}
              onChanged={reload}
            />
          ) : (
            <BulkDialog
              exam={exam}
              action={bulk}
              participants={roster.participants}
              strikeLimit={roster.strikeLimit}
              onClose={closeBulk}
              onChanged={reload}
            />
          )}
        </Suspense>
      ) : null}
    </>
  );
}

export default function MonitoringPage({ timeZone }: { timeZone?: string }) {
  const { t } = useTranslation();
  const { id = "" } = useParams();
  const title = useExamTitle(id);
  const { data: roster, error, load, reload, disconnected } = useRoster(id);
  const canReport = useCan("violations:view");
  const blocked = error !== null && (roster === undefined || isFinal(error));

  return (
    <section className="flex flex-col gap-4">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <div className="flex flex-wrap items-center gap-x-3">
            <h1 className="text-title-lg font-semibold text-foreground">{t("monitoring.title")}</h1>
            <RealtimeStatus disconnected={disconnected} />
          </div>
          <p className="text-sm text-muted-foreground">{title.data}</p>
        </div>
        <div className="flex flex-wrap gap-2">
          {canReport ? (
            <Link
              to={`/admin/exams/${id}/violations`}
              className={buttonVariants({ variant: "outline" })}
            >
              {t("monitoring.violation_report")}
            </Link>
          ) : null}
          <Link to="/admin/exams" className={buttonVariants({ variant: "outline" })}>
            {t("monitoring.back")}
          </Link>
        </div>
      </div>
      {blocked ? (
        <div className="flex flex-col items-center gap-3 py-10">
          <p role="alert" className="text-destructive">
            {errorMessage(error)}
          </p>
          <Button variant="outline" size="sm" onClick={() => void load().catch(() => undefined)}>
            {t("common.actions.retry")}
          </Button>
        </div>
      ) : roster ? (
        <Participants key={id} exam={id} roster={roster} reload={reload} timeZone={timeZone} />
      ) : (
        <div role="status">
          <span className="sr-only">{t("common.status.loading")}</span>
          <div className="grid grid-cols-2 gap-3 sm:grid-cols-3 xl:grid-cols-6" aria-hidden="true">
            {[0, 1, 2, 3, 4, 5].map((card) => (
              <Skeleton key={card} className="h-17 w-full rounded-xl" />
            ))}
          </div>
        </div>
      )}
    </section>
  );
}
