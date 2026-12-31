// Teks satu kejadian. Susunannya sepadan dengan berkas Excel yang ditulis server
// (`crates/application/src/violation_report/export.rs`); E2E membandingkan keduanya.
import type { TFunction } from "i18next";

import type { Entry, Kind } from "./api";

/** Urutan tombol saringan; juga seluruh jenis yang dikenal server. */
export const KINDS = [
  "violation",
  "focus_indicator",
  "warning",
  "force_submit",
  "time_extension",
  "device_request",
] as const satisfies readonly Kind[];

/** Waktu ISO menjadi teks di zona sekolah. */
type When = (iso: string) => string;

export function describe(t: TFunction, entry: Entry): string {
  switch (entry.kind) {
    case "violation":
      return t(`violations.violation.${entry.data.type}`);
    case "focus_indicator":
      return t(`violations.focus_indicator.${entry.data.type}`);
    case "warning":
      return entry.data.message;
    case "force_submit": {
      const text = t(entry.data.reason ? "violations.force.time_over" : "violations.force.staff");
      return entry.data.previous_status === "diblokir"
        ? `${text} ${t("violations.force.blocked")}`
        : text;
    }
    case "time_extension": {
      const { minutes, reason, session_slot_name: session } = entry.data;
      const text = session
        ? t("violations.extension.session", { minutes, session })
        : t("violations.extension.one", { minutes });
      return reason ? `${text}: ${reason}` : text;
    }
    case "device_request": {
      const { kind, device_label: next, previous_device_label: previous } = entry.data;
      const devices = [previous, next].filter(Boolean).join(" → ");
      const text = t(`violations.device.${kind}`);
      return devices ? `${text}: ${devices}` : text;
    }
  }
}

export function statusText(t: TFunction, entry: Entry, when: When): string | null {
  switch (entry.kind) {
    case "violation": {
      const { unblocked, resolved } = entry.data;
      const marks = [
        unblocked &&
          t("violations.mark.unblocked", { name: unblocked.by_name, time: when(unblocked.at) }),
        resolved &&
          t("violations.mark.resolved", { name: resolved.by_name, time: when(resolved.at) }),
      ].filter(Boolean);
      return marks.length > 0 ? marks.join("; ") : null;
    }
    case "focus_indicator":
      return t("violations.status.indicator");
    case "warning":
      return entry.data.acknowledged_at
        ? t("violations.status.acknowledged", { time: when(entry.data.acknowledged_at) })
        : t("violations.status.unacknowledged");
    case "device_request": {
      const { status, used_at: usedAt, decided_at: decidedAt, reason } = entry.data;
      const at = usedAt ?? decidedAt;
      const text = t(`violations.status.${usedAt ? "used" : status}`);
      const timed = at ? `${text} (${when(at)})` : text;
      return reason ? `${timed}: ${reason}` : timed;
    }
    default:
      return null;
  }
}
