// Halaman pengerjaan `/exam/:id/kerjakan` (PRD STU-03, 05, 06, 14; FE §11.1–§11.3; Q-149 a, Q-150 a).
// Shell-nya sendiri, di luar `ExamLayout`: baris ujian, timer, soal, panel nomor, dan navigasi.
import {
  type ReactNode,
  useEffect,
  useEffectEvent,
  useRef,
  useState,
  useSyncExternalStore,
} from "react";
import { useTranslation } from "react-i18next";
import { Navigate, useNavigate, useParams } from "react-router";

import type { AnswerValue } from "@/shared/lib/answer-value";
import { errorMessage } from "@/shared/lib/api-client";
import { cn } from "@/shared/lib/cn";
import type { LocalExam, LocalReport } from "@/shared/lib/offline";
import { useServerEvents } from "@/shared/lib/realtime";
import { enterFullscreen, wantsFullscreen } from "@/shared/lib/screen";
import { clockNow, type ServerClock, watchClockJump } from "@/shared/lib/server-clock";
import { useSession } from "@/shared/lib/session";
import { onSessionEnding } from "@/shared/lib/session-ending";
import { useTheme } from "@/shared/lib/theme";
import { useIsMobile } from "@/shared/lib/use-mobile";
import { useQuestionZoom } from "@/shared/lib/zoom";
import { Badge } from "@/shared/ui/badge";
import { Button } from "@/shared/ui/button";
import { Checkbox } from "@/shared/ui/checkbox";
import {
  ChevronDownIcon,
  ChevronRightIcon,
  LayoutGridIcon,
  MoonIcon,
  SunIcon,
} from "@/shared/ui/icons";
import { MarkdownRenderer } from "@/shared/ui/markdown-renderer";
import { Sheet, SheetContent, SheetHeader, SheetTitle } from "@/shared/ui/sheet";
import { Skeleton } from "@/shared/ui/skeleton";
import { toast } from "@/shared/ui/toast";

import {
  type ExamState,
  type Paper,
  reportIndicator,
  reportViolation,
  saveAnswer,
  syncAnswers,
} from "../api";
import { useHoldNotices, useProctorNotices } from "../proctor/context";
import { proctorEvent } from "../proctor/events";
import { useExamState, useLocalExam, usePaper, useRefreshExamList } from "../queries";
import { AnswerSaver, type SaverView, stoppedBy } from "../work/answer-saver";
import { AnswerInput } from "../work/AnswerInput";
import { ResumeGate, SpoofedNotice, ViolationDialog } from "../work/AntiCheatViews";
import { Countdown, WallClock } from "../work/clock-view";
import { AutoFinishDialog, FinishDialog } from "../work/FinishDialogs";
import { shortcutOf } from "../work/keyboard";
import { NumberPanel } from "../work/NumberPanel";
import { ownRequests } from "../work/own-requests";
import { ReportQueue } from "../work/report-queue";
import { StudentBadge } from "../work/StudentBadge";
import { useAntiCheat } from "../work/use-anticheat";
import { useExamMedia } from "../work/use-exam-media";
import { type FinishResult, useFinish } from "../work/use-finish";
import { isAnswered, pickByLetter } from "../work/value";
import { ZoomButtons } from "../work/ZoomButtons";

/** Uraian dikirim 1 detik setelah berhenti mengetik (Q-149). */
const TYPING_MS = 1_000;

export default function WorkPage({ title, timeZone }: { title: string; timeZone?: string }) {
  const { t } = useTranslation();
  const { id = "" } = useParams();
  const paper = usePaper(id);
  const state = useExamState(id);
  const local = useLocalExam(paper.data);
  const { receive } = useProctorNotices();
  const warnings = state.data?.warnings;
  useEffect(() => {
    if (warnings) receive(id, warnings);
  }, [id, warnings, receive]);

  const stopped = stoppedBy(paper.error) ?? stoppedBy(state.error);
  if (stopped?.reason === "signed_out") return <SignedOutNotice />;
  if (stopped) {
    return <Leave id={id} status={stopped.reason === "not_running" ? stopped.status : null} />;
  }
  if (state.data && state.data.status !== "berlangsung") {
    return <Leave id={id} status={state.data.status} />;
  }
  if (paper.data && state.data && local.data !== undefined) {
    return (
      <Workspace
        key={paper.data.participant_id}
        id={id}
        title={title}
        timeZone={timeZone}
        paper={paper.data}
        state={state.data}
        local={local.data}
        reload={async () => (await state.refetch()).data}
      />
    );
  }
  const error = paper.error ?? state.error;
  if (error) {
    return (
      <main role="alert" className="flex flex-col items-start gap-3 p-4">
        <p className="text-destructive">{errorMessage(error)}</p>
        <Button
          variant="outline"
          onClick={() => {
            void paper.refetch();
            void state.refetch();
          }}
        >
          {t("student_exams.list.retry")}
        </Button>
      </main>
    );
  }
  return (
    <main aria-busy className="flex flex-col gap-3 p-4">
      <Skeleton className="h-14 w-full" />
      <Skeleton className="h-80 w-full" />
    </main>
  );
}

/** Pengerjaan berakhir di luar halaman ini: sudah dikumpulkan → hasil; selain itu → daftar ujian. */
function Leave({ id, status }: { id: string; status: string | null }) {
  const { t } = useTranslation();
  const finished = status === "selesai";
  const refreshList = useRefreshExamList();
  useEffect(refreshList, [refreshList]);
  useEffect(() => {
    if (finished) return;
    toast.add({
      id: "exam-stopped",
      title: t(
        status === "diblokir" ? "student_exams.work.blocked" : "student_exams.work.not_running",
      ),
      type: "error",
    });
  }, [finished, status, t]);
  return <Navigate to={finished ? `/exam/${id}/hasil` : "/exam"} replace />;
}

/** Sesi sudah berakhir, misalnya karena perangkat lain masuk selagi perangkat ini offline. */
function SignedOutNotice() {
  useEffect(() => {
    // Sesi yang sudah dikosongkan ditangani `RequireAuth`; sisanya memakai dialog sesi berakhir.
    const { accessToken, ended, end } = useSession.getState();
    if (accessToken !== null && ended === null) end("force_logout");
  }, []);
  return null;
}

type LoadedState = ExamState & { clock: ServerClock };

function createQueues(id: string, paper: Paper, state: LoadedState, local: LocalExam | null) {
  const own = ownRequests();
  const saver = new AnswerSaver(
    {
      save: (draft) => own(() => saveAnswer(id, draft)),
      sync: (drafts) => own(() => syncAnswers(id, drafts)),
    },
    local,
  );
  const known = new Set(paper.questions.map((item) => item.id));
  saver.merge(state.answers);
  saver.restore((local?.pending ?? []).filter((item) => known.has(item.question)));
  const body = (report: LocalReport) => ({
    client_event_id: report.id,
    type: report.type,
    occurred_at: report.occurredAt,
  });
  const reports = new ReportQueue(
    {
      answersFirst: () => saver.drain(),
      violation: (report) => own(() => reportViolation(id, body(report))),
      indicator: (report) => own(() => reportIndicator(id, body(report))),
    },
    local,
  );
  return { saver, reports };
}

function Workspace({
  id,
  title,
  timeZone,
  paper,
  state,
  local,
  reload,
}: {
  id: string;
  title: string;
  timeZone?: string;
  paper: Paper;
  state: LoadedState;
  local: LocalExam | null;
  reload: () => Promise<LoadedState | undefined>;
}) {
  const { t } = useTranslation();
  const navigate = useNavigate();
  const wide = !useIsMobile();
  const [{ saver, reports }] = useState(() => createQueues(id, paper, state, local));
  const view = useSyncExternalStore(saver.subscribe, saver.getView);
  const [index, setIndex] = useState(0);
  // Layar lebar: panel di samping, terbuka sejak awal. Layar sempit: lembar yang menutupi soal.
  const [asideOpen, setAsideOpen] = useState(true);
  const [sheetOpen, setSheetOpen] = useState(false);
  const [confirming, setConfirming] = useState(false);
  const [expired, setExpired] = useState(false);
  /** Siswa sudah menekan *Selesai*; jawaban terkunci sampai submit diterima server. */
  const [queued, setQueued] = useState(local !== null && local.submitKey !== null);
  const [left, setLeft] = useState<{ status: string | null } | null>(null);
  /** Siswa masuk lewat klik, sehingga layar penuh sudah diminta (Q-152 a). */
  const [entered, setEntered] = useState(
    () => !wantsFullscreen() || document.fullscreenElement !== null,
  );
  const [extension, setExtension] = useState<Extension | null>(null);
  const attempt = useFinish(id, saver, reports, local);
  const media = useExamMedia(paper);
  const [zoom, attachZoom] = useQuestionZoom(useSession((session) => session.user?.id) ?? "");
  const content = useRef<HTMLDivElement>(null);

  const { questions } = paper;
  const question = questions[index];
  const answer = question ? view.answers.get(question.id) : undefined;
  const value = answer?.value ?? null;
  const passage = paper.passages.find((item) => item.id === question?.passage_id);
  const deadline = state.deadline ?? paper.deadline;
  const timeUp = expired || view.stopped?.reason === "time_over";
  const empty = questions.filter((q) => !isAnswered(view.answers.get(q.id)?.value ?? null)).length;
  const doubtful = questions.filter((q) => view.answers.get(q.id)?.doubtful).length;
  const guard = useAntiCheat(reports, entered && !queued && !timeUp && !view.stopped && !left);

  useEffect(() => {
    saver.start();
    return () => saver.stop();
  }, [saver]);
  useEffect(() => saver.merge(state.answers), [saver, state.answers]);
  useEffect(() => onSessionEnding(() => saver.drain()), [saver]);

  const resync = useEffectEvent(() => void reload());
  useEffect(() => watchClockJump(() => resync()), []);

  /** Tenggat tidak ada di eventnya; siswa hanya diberi tahu bila tenggatnya memang mundur (ADR-0029). */
  async function extend({ minutes, reason }: Extension) {
    const fresh = await reload();
    if (fresh?.deadline && Date.parse(fresh.deadline) > Date.parse(deadline)) {
      setExtension({ minutes, reason });
    }
  }
  // Tenggat, status, dan teguran terbaru; juga setelah sambungan realtime sempat putus (FE §10.3).
  useServerEvents(
    (raw) => {
      const event = proctorEvent(raw);
      if (event?.examId !== id) return;
      if (event.type === "time_extension") void extend(event);
      else if (event.type === "unblocked" || event.type === "reopened") void reload();
    },
    () => void reload(),
  );

  const unsaved = view.pending > 0;
  useEffect(() => {
    if (!unsaved) return;
    const warn = (event: BeforeUnloadEvent) => event.preventDefault();
    window.addEventListener("beforeunload", warn);
    return () => window.removeEventListener("beforeunload", warn);
  }, [unsaved]);

  /** Tenggat dipastikan ke server dulu: pengawas mungkin baru mengubahnya. */
  async function expire() {
    const fresh = await reload().catch(() => undefined);
    if (fresh?.deadline && Date.parse(fresh.deadline) - clockNow(fresh.clock) > 1_000) return;
    setExpired(true);
  }

  async function finish(): Promise<FinishResult> {
    const result = await attempt();
    if (result.kind === "done") void navigate(`/exam/${id}/hasil`, { replace: true });
    if (result.kind === "stopped" && result.stopped.reason === "not_running") {
      setLeft({ status: result.stopped.status });
    }
    setQueued(result.kind === "waiting" || result.kind === "closed");
    if (queued && result.kind === "failed") {
      toast.add({ id: "exam-submit", title: result.message, type: "error" });
    }
    return result;
  }

  const toList = () => void navigate("/exam", { replace: true });

  function go(next: number) {
    if (next < 0 || next >= questions.length || next === index) return;
    if (question) saver.sendNow(question.id);
    // Wacana yang sama tetap terpasang di soal berikutnya, jadi pemutarnya dihentikan di sini (STU-09).
    for (const player of content.current?.querySelectorAll("audio, video") ?? []) {
      (player as HTMLMediaElement).pause();
    }
    setIndex(next);
    window.scrollTo({ top: 0 });
  }

  function change(next: AnswerValue) {
    if (!question) return;
    saver.set(question.id, { value: next }, question.type === "essay" ? TYPING_MS : 0);
  }

  const gated = !entered && !queued && !timeUp;
  // Satu dialog pada satu waktu: pemberitahuan pengawas dulu, lalu peringatan pelanggaran, lalu lainnya.
  // Pengumpulan otomatis didahulukan; pemberitahuan tampil sesudahnya.
  const collecting = timeUp || queued;
  useHoldNotices(collecting);
  const noticed = useProctorNotices().showing;
  const covered = noticed || guard.warning !== null;
  const modal = confirming || collecting || gated || covered || (sheetOpen && !wide);
  const onKey = useEffectEvent((event: KeyboardEvent) => {
    const shortcut = modal ? null : shortcutOf(event);
    if (!shortcut || !question) return;
    if (shortcut.kind === "letter") {
      const next = pickByLetter(question, value, shortcut.key);
      if (next === undefined) return;
      change(next);
    } else {
      go(index + (shortcut.kind === "next" ? 1 : -1));
    }
    // Panah kiri/kanan tidak ikut menggeser pilihan kotak radio yang sedang fokus.
    event.preventDefault();
  });
  useEffect(() => {
    const listener = (event: KeyboardEvent) => onKey(event);
    window.addEventListener("keydown", listener);
    return () => window.removeEventListener("keydown", listener);
  }, []);

  if (view.stopped?.reason === "signed_out") return <SignedOutNotice />;
  const stopped =
    left ?? guard.stopped ?? (view.stopped?.reason === "not_running" ? view.stopped : null);
  if (stopped) return <Leave id={id} status={stopped.status} />;
  if (gated) {
    return (
      <ResumeGate
        title={paper.title}
        onResume={() => void enterFullscreen().then(() => setEntered(true))}
      >
        <Countdown clock={state.clock} deadline={deadline} onExpire={() => void expire()} />
      </ResumeGate>
    );
  }

  const panel = (
    <NumberPanel
      questions={questions}
      answers={view.answers}
      current={index}
      onPick={(next) => {
        go(next);
        setSheetOpen(false);
      }}
    />
  );
  const last = index === questions.length - 1;
  const heading = question ? `question-${question.id}` : "question";

  return (
    <div className="flex min-h-svh flex-col bg-background text-foreground">
      <header className="sticky top-0 z-20 border-b border-border bg-card">
        <div className="flex items-center justify-between gap-3 px-4 py-2">
          <div className="min-w-0">
            <h1 className="truncate font-semibold">{paper.title}</h1>
            <p className="truncate text-xs text-muted-foreground">{title}</p>
          </div>
          <div className="flex shrink-0 items-center gap-3">
            <WallClock clock={state.clock} timeZone={timeZone} />
            <ThemeToggle />
            <StudentBadge student={paper.student} />
          </div>
        </div>
        <div className="flex flex-wrap items-center gap-x-3 gap-y-2 border-t border-border px-4 py-2">
          <span role="status" className="text-sm font-semibold tabular-nums">
            {t("student_exams.work.position", {
              number: question?.number ?? 0,
              total: questions.length,
            })}
          </span>
          {question ? (
            <Badge variant="outline">
              {t(`common.question_type.${question.type}`, { defaultValue: question.type })}
            </Badge>
          ) : null}
          <SaveStatus
            pending={view.pending}
            overdue={view.overdue}
            rejected={answer?.rejected ?? false}
          />
          <div className="ml-auto flex flex-wrap items-center justify-end gap-2">
            <ZoomButtons zoom={zoom} />
            <Countdown clock={state.clock} deadline={deadline} onExpire={() => void expire()} />
            <Button
              variant="outline"
              size="icon-lg"
              aria-expanded={wide ? asideOpen : sheetOpen}
              aria-label={t("student_exams.work.panel_toggle")}
              onClick={() => (wide ? setAsideOpen(!asideOpen) : setSheetOpen(true))}
            >
              <LayoutGridIcon aria-hidden="true" />
            </Button>
          </div>
        </div>
        {view.overdue && view.pending > 0 ? (
          <UnsavedBanner view={view} onSend={saver.flush} />
        ) : null}
        {guard.spoofed ? <SpoofedNotice onClose={guard.closeSpoofed} /> : null}
        <div role="status">
          {extension ? (
            <ExtensionNotice extension={extension} onClose={() => setExtension(null)} />
          ) : null}
        </div>
      </header>

      <div className="mx-auto flex w-full max-w-7xl flex-1 items-start gap-4 p-4">
        {/* Kata yang terlalu lebar pada ukuran besar digulir di sini; tajuk dan tombol tetap di tempat. */}
        <main ref={content} className="min-w-0 flex-1 overflow-x-auto">
          <div
            ref={attachZoom}
            data-testid="question-zoom"
            className="flex touch-pan-x touch-pan-y flex-col gap-4"
            style={{ zoom: zoom.scale / 100 }}
          >
            {passage ? (
              <Passage key={passage.id} title={passage.title}>
                <MarkdownRenderer media={media}>{passage.content}</MarkdownRenderer>
              </Passage>
            ) : null}
            {question ? (
              <article
                key={question.id}
                aria-labelledby={heading}
                className="flex flex-col gap-4 rounded-lg border border-border bg-card p-4"
              >
                <h2 id={heading} className="sr-only">
                  {t("student_exams.work.question", { number: question.number })}
                </h2>
                <MarkdownRenderer media={media}>{question.content}</MarkdownRenderer>
                <AnswerInput
                  question={question}
                  value={value}
                  media={media}
                  labelledBy={heading}
                  onChange={change}
                />
              </article>
            ) : (
              <p>{t("student_exams.work.no_questions")}</p>
            )}
          </div>
        </main>
        {wide && asideOpen ? (
          <aside
            aria-label={t("student_exams.work.panel")}
            className="sticky top-32 max-h-[calc(100svh-13rem)] w-72 shrink-0 overflow-y-auto rounded-lg border border-border bg-card p-4"
          >
            {panel}
          </aside>
        ) : null}
      </div>

      <footer className="sticky bottom-0 z-10 border-t border-border bg-card px-4 py-3">
        <div className="mx-auto flex max-w-7xl flex-wrap items-center justify-between gap-2">
          <Button
            variant="outline"
            className="h-10 px-4"
            disabled={index === 0}
            onClick={() => go(index - 1)}
          >
            <ChevronRightIcon aria-hidden="true" className="rotate-180" />
            <span className="max-sm:sr-only">{t("student_exams.work.previous")}</span>
          </Button>
          {question ? (
            <label
              className={cn(
                "flex h-10 cursor-pointer items-center gap-2 rounded-lg border px-4 text-sm font-medium",
                answer?.doubtful ? "border-warning bg-warning/15" : "border-border",
              )}
            >
              <Checkbox
                checked={answer?.doubtful ?? false}
                onCheckedChange={(checked) => saver.set(question.id, { doubtful: checked })}
              />
              {t("student_exams.work.doubtful")}
            </label>
          ) : null}
          {last || !question ? (
            <Button className="h-10 px-4" onClick={() => setConfirming(true)}>
              {t("student_exams.work.finish")}
            </Button>
          ) : (
            <Button className="h-10 px-4" onClick={() => go(index + 1)}>
              <span className="max-sm:sr-only">{t("student_exams.work.next")}</span>
              <ChevronRightIcon aria-hidden="true" />
            </Button>
          )}
        </div>
      </footer>

      {!wide ? (
        <Sheet open={sheetOpen && !covered} onOpenChange={setSheetOpen}>
          <SheetContent side="right" className="overflow-y-auto">
            <SheetHeader>
              <SheetTitle>{t("student_exams.work.panel")}</SheetTitle>
            </SheetHeader>
            <div className="px-4 pb-4">{panel}</div>
          </SheetContent>
        </Sheet>
      ) : null}
      <FinishDialog
        open={confirming && !collecting && !covered}
        empty={empty}
        doubtful={doubtful}
        finish={finish}
        onClose={() => setConfirming(false)}
      />
      {collecting ? <AutoFinishDialog timeUp={timeUp} finish={finish} onLeave={toList} /> : null}
      {guard.warning && !collecting && !noticed ? (
        <ViolationDialog
          warning={guard.warning}
          onBack={() => void enterFullscreen().then(guard.dismiss)}
        />
      ) : null}
    </div>
  );
}

function Passage({ title, children }: { title: string; children: ReactNode }) {
  return (
    <details open className="group rounded-lg border border-border bg-card">
      <summary className="flex cursor-pointer list-none items-center justify-between gap-2 p-4 font-semibold">
        {title}
        <ChevronDownIcon
          aria-hidden="true"
          className="size-4 shrink-0 transition-transform group-open:rotate-180"
        />
      </summary>
      <div className="border-t border-border p-4">{children}</div>
    </details>
  );
}

type Extension = { minutes: number; reason: string };

/** Tambahan waktu dari pengawas (STU-10). */
function ExtensionNotice({
  extension: { minutes, reason },
  onClose,
}: {
  extension: Extension;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  return (
    <div className="flex flex-wrap items-center justify-between gap-x-4 gap-y-2 border-t border-success bg-success/15 px-4 py-2">
      <p className="min-w-0 text-sm break-words">
        <strong>{t("student_exams.extension.title", { minutes })}</strong>{" "}
        {reason ? t("student_exams.extension.reason", { reason }) : null}
      </p>
      <Button variant="outline" onClick={onClose}>
        {t("student_exams.extension.close")}
      </Button>
    </div>
  );
}

/** *"N jawaban belum tersimpan"* dan *Kirim sekarang* (STU-06). */
function UnsavedBanner({ view, onSend }: { view: SaverView; onSend: () => void }) {
  const { t } = useTranslation();
  return (
    <div className="flex flex-wrap items-center justify-between gap-x-4 gap-y-2 border-t border-warning bg-warning/15 px-4 py-2">
      <p role="status" className="text-sm">
        <strong>{t("student_exams.work.unsaved.title", { total: view.pending })}</strong>{" "}
        {t(view.kept ? "student_exams.work.unsaved.kept" : "student_exams.work.unsaved.not_kept")}
      </p>
      <Button variant="outline" disabled={view.sending} onClick={onSend}>
        {t(view.sending ? "student_exams.work.unsaved.sending" : "student_exams.work.unsaved.send")}
      </Button>
    </div>
  );
}

function SaveStatus({
  pending,
  overdue,
  rejected,
}: {
  pending: number;
  overdue: boolean;
  rejected: boolean;
}) {
  const { t } = useTranslation();
  if (rejected) {
    return (
      <span role="alert" className="text-xs text-destructive">
        {t("student_exams.work.save.rejected")}
      </span>
    );
  }
  // Pita sudah menyebut jumlahnya.
  if (overdue) return null;
  return (
    <span className="text-xs text-muted-foreground">
      {t(pending > 0 ? "student_exams.work.save.saving" : "student_exams.work.save.saved")}
    </span>
  );
}

function ThemeToggle() {
  const { t } = useTranslation();
  const { mode, toggle } = useTheme();
  return (
    <Button
      variant="outline"
      size="icon-lg"
      aria-label={t(mode === "dark" ? "common.header.theme_light" : "common.header.theme_dark")}
      onClick={toggle}
    >
      {mode === "dark" ? <SunIcon aria-hidden="true" /> : <MoonIcon aria-hidden="true" />}
    </Button>
  );
}
