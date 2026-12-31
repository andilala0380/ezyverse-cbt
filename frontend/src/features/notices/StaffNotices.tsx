// Kartu notifikasi di semua halaman staf sekolah (PRD NTF-01..04, AUTH-07; ADR-0033). Yang terlewat
// saat koneksi putus tidak ditampilkan ulang: lonceng yang menyimpannya.
import { useMutation } from "@tanstack/react-query";
import type { TFunction } from "i18next";
import { useEffect, useReducer, useRef, useState } from "react";
import { useTranslation } from "react-i18next";

import { errorMessage } from "@/shared/lib/api-client";
import { useCan } from "@/shared/lib/authz";
import { playChime } from "@/shared/lib/chime";
import { useServerEvents } from "@/shared/lib/realtime";
import { useMediaQuery } from "@/shared/lib/use-mobile";
import { ConfirmDialog } from "@/shared/ui/confirm-dialog";
import { DeviceNoticeCard, type DeviceNotice } from "@/shared/ui/device-notice-card";
import { SystemNoticeCard } from "@/shared/ui/system-notice-card";
import { toast } from "@/shared/ui/toast";
import { ViolationToastStack, type ViolationNotice } from "@/shared/ui/violation-toast-stack";

import { endStudentSession } from "./api";
import {
  hasExpiring,
  NO_NOTICES,
  noticesReducer,
  readEvent,
  rings,
  type Incoming,
  type NoticeAction,
} from "./notices";

const MAX_CARDS = 4;
/** Layar ponsel: satu kartu pelanggaran agar halaman di belakangnya tetap terlihat. */
const PHONE = "(max-width: 639px)";
const CHIME_GAP_MS = 10_000;
/** Pembaca layar mendapat satu ringkasan per gelombang, bukan satu kalimat per kejadian. */
const ANNOUNCE_MS = 3_000;
/** Sesudah dibacakan, teksnya dikosongkan agar kejadian lama tidak ditemukan pembaca layar. */
const SPOKEN_MS = 2_000;
const EXPIRE_TICK_MS = 500;

/** Kartu yang sedang dibaca dengan kursor atau keyboard tidak ditutup. */
function isHeld(root: HTMLElement | null): boolean {
  if (!root) return false;
  if (root.matches(":focus-visible") || root.querySelector(":focus-visible")) return true;
  return window.matchMedia("(hover: hover)").matches && root.matches(":hover");
}

/** `[kunci, kalimat]`; kejadian dengan kunci yang sama dibacakan sekali. */
function describe(t: TFunction, incoming: Incoming): [string, string] | null {
  switch (incoming.type) {
    case "violation": {
      const { exam, student, name, kind, blocked } = incoming.notice;
      const type = t(`notices.violation.type.${kind}`);
      const text = blocked
        ? t("notices.violation.announce_blocked", { name, type })
        : t("notices.violation.announce", { name, type });
      return [`${exam}:${student}`, text];
    }
    case "device": {
      const { student, name, kind } = incoming.notice;
      const text = t("notices.device.announce", { name, kind: t(`notices.device.kind.${kind}`) });
      return [student, text];
    }
    case "system": {
      const { exam, title, count } = incoming.notice;
      return [exam, t("notices.system.announce", { title, total: count })];
    }
    case "decided":
      return null;
  }
}

export function StaffNotices() {
  const { t } = useTranslation();
  const [notices, dispatch] = useReducer(noticesReducer, NO_NOTICES);
  const [ending, setEnding] = useState<DeviceNotice | null>(null);
  const [spoken, setSpoken] = useState("");
  const root = useRef<HTMLElement>(null);
  const rungAt = useRef(Number.NEGATIVE_INFINITY);
  const unspoken = useRef(new Map<string, string>());
  const speaking = useRef<ReturnType<typeof setTimeout>>(undefined);
  const canMonitor = useCan("exams:monitor");
  const canEndSession = useCan("students:end_session");
  const phone = useMediaQuery(PHONE);

  const speak = () => {
    const texts = [...unspoken.current.values()];
    unspoken.current.clear();
    speaking.current = undefined;
    const latest = texts.at(-1) ?? "";
    setSpoken(
      texts.length > 1 ? t("notices.announce_many", { total: texts.length, latest }) : latest,
    );
  };

  useServerEvents(
    (event) => {
      const now = performance.now();
      const incoming = readEvent(event, now);
      if (!incoming) return;
      dispatch(incoming);
      if (rings(incoming) && now - rungAt.current >= CHIME_GAP_MS) {
        rungAt.current = now;
        playChime();
      }
      const described = describe(t, incoming);
      if (!described) return;
      unspoken.current.set(...described);
      speaking.current ??= setTimeout(speak, ANNOUNCE_MS);
    },
    () => undefined,
  );
  useEffect(
    () => () => {
      clearTimeout(speaking.current);
      speaking.current = undefined;
    },
    [],
  );

  useEffect(() => {
    if (!spoken) return;
    const timer = setTimeout(() => setSpoken(""), SPOKEN_MS);
    return () => clearTimeout(timer);
  }, [spoken]);

  const expiring = hasExpiring(notices);
  useEffect(() => {
    if (!expiring) return;
    const timer = setInterval(() => {
      if (!isHeld(root.current)) dispatch({ type: "expire", now: performance.now() });
    }, EXPIRE_TICK_MS);
    return () => clearInterval(timer);
  }, [expiring]);

  /** Tombol yang ditekan ikut hilang, jadi fokus pindah ke wadahnya. */
  const close = (action: NoticeAction) => {
    root.current?.focus({ preventScroll: true });
    dispatch(action);
  };

  const closeViolation = ({ exam, student }: ViolationNotice) =>
    close({ type: "close_violation", exam, student });
  const closeViolations = () => close({ type: "close_violations" });
  const closeDevice = ({ student }: DeviceNotice) => close({ type: "close_device", student });
  const closeDevices = () => close({ type: "close_devices" });
  const closeSystem = (exam: string) => close({ type: "close_system", exam });

  const { violations, devices, system } = notices;
  const empty = violations.length + devices.length + system.length === 0;
  return (
    <>
      <div aria-live="polite" className="sr-only">
        {spoken}
      </div>
      {empty ? null : (
        <section
          ref={root}
          aria-label={t("notices.title")}
          tabIndex={-1}
          className="pointer-events-none fixed inset-x-4 bottom-4 z-40 flex max-h-[45dvh] flex-col gap-2 overflow-y-auto outline-none sm:left-auto sm:max-h-[calc(100dvh-6rem)] sm:w-96"
        >
          {/* Yang mendesak di atas agar tetap terlihat saat kartunya lebih tinggi dari layar. */}
          <ViolationToastStack
            notices={violations}
            max={phone ? 1 : MAX_CARDS}
            canMonitor={canMonitor}
            onClose={closeViolation}
            onCloseAll={closeViolations}
          />
          <DeviceNoticeCard
            notices={devices}
            canMonitor={canMonitor}
            canEndSession={canEndSession}
            onClose={closeDevice}
            onCloseAll={closeDevices}
            onEndSession={setEnding}
          />
          {system.map((notice) => (
            <SystemNoticeCard
              key={notice.exam}
              notice={notice}
              canMonitor={canMonitor}
              onClose={() => closeSystem(notice.exam)}
            />
          ))}
        </section>
      )}
      {ending ? (
        <EndSessionDialog
          notice={ending}
          onClose={() => setEnding(null)}
          onEnded={() => {
            dispatch({ type: "close_device", student: ending.student });
            setEnding(null);
          }}
        />
      ) : null}
    </>
  );
}

function EndSessionDialog({
  notice: { student, name },
  onClose,
  onEnded,
}: {
  notice: DeviceNotice;
  onClose: () => void;
  onEnded: () => void;
}) {
  const { t } = useTranslation();
  const end = useMutation({
    mutationFn: () => endStudentSession(student),
    onSuccess: () => {
      toast.add({ type: "success", title: t("notices.device.ended") });
      onEnded();
    },
  });
  return (
    <ConfirmDialog
      open
      title={t("notices.device.end_title", { name })}
      description={t("notices.device.end_description", { name })}
      confirmLabel={t("notices.device.end_session")}
      destructive
      pending={end.isPending}
      error={end.error ? errorMessage(end.error) : null}
      onConfirm={() => end.mutate()}
      onCancel={onClose}
    />
  );
}
