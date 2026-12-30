// Tindakan pengawas di semua halaman siswa (PRD STU-11, AC-05, 7.3; FE §10.4; Q-169 a): teguran, ujian
// dikumpulkan (juga oleh sistem, Q-171 a), blokir dibuka, dan ujian dibuka kembali. Dialognya tampil satu per satu menurut urutan
// kedatangan. Tambahan waktu ditangani halaman pengerjaan, yang memegang tenggatnya.
import { useQueryClient } from "@tanstack/react-query";
import { type ReactNode, useCallback, useEffect, useMemo, useRef, useState } from "react";
import { matchPath, useLocation, useNavigate } from "react-router";

import { pendingWarningAcks, queueWarningAck } from "@/shared/lib/offline";
import { useServerEvents } from "@/shared/lib/realtime";
import { enterFullscreen } from "@/shared/lib/screen";

import type { StudentExams } from "../api";
import { studentExamKeys, useRefreshExamList } from "../queries";

import { ProctorNoticesContext } from "./context";
import { proctorEvent, type ProctorWarning } from "./events";
import { CollectedDialog, ProctorWarningModal, ResumeDialog } from "./ProctorDialogs";
import { useAcknowledgeWarning } from "./use-acknowledge";

type Notice =
  | { kind: "warning"; examId: string; warning: ProctorWarning }
  | { kind: "collected"; examId: string; timeOver: boolean }
  | { kind: "unblocked" | "reopened"; examId: string };

export function ProctorNotices({ timeZone, children }: { timeZone?: string; children: ReactNode }) {
  const [queue, setQueue] = useState<Notice[]>([]);
  const [holds, setHolds] = useState(0);
  /** Teguran yang sudah diterima atau dikonfirmasi: event dan `/state` membawa ID yang sama. */
  const seen = useRef(new Set<string>());
  const client = useQueryClient();
  const navigate = useNavigate();
  const { pathname } = useLocation();
  const refreshList = useRefreshExamList();
  const send = useAcknowledgeWarning();

  const receive = useCallback((examId: string, warnings: ProctorWarning[]) => {
    const fresh = warnings.filter(({ id }) => !seen.current.has(id));
    if (fresh.length === 0) return;
    for (const { id } of fresh) seen.current.add(id);
    setQueue((now) => [
      ...now,
      ...fresh.map((warning) => ({ kind: "warning" as const, examId, warning })),
    ]);
  }, []);
  const hold = useCallback(() => {
    setHolds((count) => count + 1);
    return () => setHolds((count) => count - 1);
  }, []);

  // Konfirmasi yang belum terkirim sebelum halaman dimuat ulang.
  useEffect(() => {
    let open = true;
    void pendingWarningAcks().then((acks) => {
      if (!open || acks.length === 0) return;
      const ids = new Set(acks.map(({ id }) => id));
      for (const id of ids) seen.current.add(id);
      setQueue((now) => now.filter((item) => item.kind !== "warning" || !ids.has(item.warning.id)));
      for (const ack of acks) send(ack);
    });
    return () => {
      open = false;
    };
  }, [send]);

  /** Pemberitahuan status yang lebih lama untuk ujian ini tidak berlaku lagi. */
  const announce = (notice: Exclude<Notice, { kind: "warning" }>) =>
    setQueue((now) => [
      ...now.filter((item) => item.kind === "warning" || item.examId !== notice.examId),
      notice,
    ]);

  useServerEvents(
    (raw) => {
      const event = proctorEvent(raw);
      if (!event) return;
      const { examId } = event;
      if (event.type === "proctor_warning") {
        receive(examId, [event.warning]);
        return;
      }
      refreshList();
      if (event.type === "time_extension") return;
      const working = matchPath("/exam/:id/kerjakan", pathname)?.params.id;
      if (event.type === "force_submitted") {
        announce({ kind: "collected", examId, timeOver: event.timeOver });
        // Siswa yang sedang mengerjakan ujian lain tidak dipindahkan.
        if (working === undefined || working === examId) {
          void navigate(`/exam/${examId}/hasil`, { replace: true });
        }
      } else if (working === undefined) {
        announce({ kind: event.type, examId });
      }
    },
    // Event yang terlewat selama terputus; sambungan pertama tidak perlu, daftarnya baru dimuat.
    (reconnected) => {
      if (reconnected) refreshList();
    },
  );

  const current = holds === 0 ? queue[0] : undefined;
  const showing = current !== undefined;
  const value = useMemo(() => ({ showing, receive, hold }), [showing, receive, hold]);
  const close = () => setQueue((now) => now.filter((item) => item !== current));
  const title = client
    .getQueryData<StudentExams>(studentExamKeys.list)
    ?.items.find((exam) => exam.id === current?.examId)?.title;

  return (
    <ProctorNoticesContext value={value}>
      {children}
      {current?.kind === "warning" ? (
        <ProctorWarningModal
          key={current.warning.id}
          warning={current.warning}
          waiting={queue.filter((item) => item.kind === "warning").length - 1}
          timeZone={timeZone}
          onAcknowledge={() => {
            const ack = { id: current.warning.id, examId: current.examId };
            close();
            void queueWarningAck(ack).then(() => send(ack));
          }}
        />
      ) : null}
      {current?.kind === "collected" ? (
        <CollectedDialog
          key={current.examId}
          title={title}
          timeOver={current.timeOver}
          onClose={close}
        />
      ) : null}
      {current?.kind === "unblocked" || current?.kind === "reopened" ? (
        <ResumeDialog
          key={current.examId}
          kind={current.kind}
          title={title}
          onClose={close}
          onResume={() =>
            // Layar penuh hanya diizinkan browser lewat klik ini.
            void enterFullscreen().then(() => {
              close();
              void navigate(`/exam/${current.examId}/kerjakan`);
            })
          }
        />
      ) : null}
    </ProctorNoticesContext>
  );
}
