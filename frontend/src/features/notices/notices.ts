// Isi kartu notifikasi staf (PRD NTF-01..04; ADR-0033): membaca event, menggabungkannya per siswa atau
// per ujian, dan membuang yang waktunya habis.
import type { ServerEvent } from "@/shared/lib/realtime";
import type { DeviceNotice } from "@/shared/ui/device-notice-card";
import type { SystemNotice } from "@/shared/ui/system-notice-card";
import type { ViolationNotice } from "@/shared/ui/violation-toast-stack";

/** Kartu pelanggaran hilang setelah 7 detik, kecuali siswanya diblokir (NTF-01). */
export const VIOLATION_MS = 7_000;
/** Info perangkat hilang setelah 20 detik; permintaan izin menunggu keputusan (NTF-03). */
export const DEVICE_INFO_MS = 20_000;

/** `at`: waktu tiba menurut `performance.now()`. */
type Timed<T> = T & { at: number };

export type Notices = {
  /** Terbaru lebih dulu. */
  violations: readonly Timed<ViolationNotice>[];
  /** Terbaru lebih dulu. */
  devices: readonly Timed<DeviceNotice>[];
  system: readonly SystemNotice[];
};

export const NO_NOTICES: Notices = { violations: [], devices: [], system: [] };

export type Incoming =
  | { type: "violation"; notice: Timed<ViolationNotice> }
  | { type: "device"; notice: Timed<DeviceNotice> }
  | { type: "decided"; students: readonly string[] }
  | { type: "system"; notice: SystemNotice };

export type NoticeAction =
  | Incoming
  | { type: "expire"; now: number }
  | { type: "close_violation"; exam: string; student: string }
  | { type: "close_violations" }
  | { type: "close_device"; student: string }
  | { type: "close_devices" }
  | { type: "close_system"; exam: string };

const REQUESTS: readonly string[] = ["approval_requested", "reset_requested"];
const DEVICE_KINDS: readonly string[] = [...REQUESTS, "account_in_use", "switched"];

export const isRequest = ({ kind }: DeviceNotice) => REQUESTS.includes(kind);

type ViolationData = {
  exam_id: string;
  student_id: string;
  student_name: string;
  class_name: string;
  exam_title: string;
  type: string;
  strikes: number;
  strike_limit: number;
  blocked: boolean;
};
type DeviceData = {
  kind: string;
  student_id: string;
  student_name: string;
  class_name: string;
  exam_id: string | null;
  device_label: string | null;
  previous_device_label: string | null;
};
type SystemData = { kind: string; exam_id: string; exam_title: string; count: number };

/** `null`: event yang tidak punya kartu, termasuk jenis yang belum dikenal. */
export function readEvent({ type, data }: ServerEvent, at: number): Incoming | null {
  if (type === "violation") {
    const v = data as ViolationData;
    return {
      type,
      notice: {
        exam: v.exam_id,
        student: v.student_id,
        name: v.student_name,
        className: v.class_name,
        examTitle: v.exam_title,
        kind: v.type,
        strikes: v.strikes,
        limit: v.strike_limit,
        blocked: v.blocked,
        at,
      },
    };
  }
  if (type === "device_event") {
    const kind = (data as { kind: string }).kind;
    if (kind === "decided") {
      return { type: "decided", students: (data as { student_ids: string[] }).student_ids };
    }
    if (!DEVICE_KINDS.includes(kind)) return null;
    const d = data as DeviceData;
    return {
      type: "device",
      notice: {
        student: d.student_id,
        name: d.student_name,
        className: d.class_name,
        exam: d.exam_id,
        kind,
        device: d.device_label,
        previous: d.previous_device_label,
        at,
      },
    };
  }
  if (type === "system_notice") {
    const s = data as SystemData;
    if (s.kind !== "auto_submit") return null;
    return { type: "system", notice: { exam: s.exam_id, title: s.exam_title, count: s.count } };
  }
  return null;
}

/** Kejadian yang berbunyi (ADR-0033). */
export function rings(incoming: Incoming): boolean {
  if (incoming.type === "violation") return true;
  return incoming.type === "device" && incoming.notice.kind !== "switched";
}

/** Ada kartu yang akan tertutup sendiri. */
export function hasExpiring({ violations, devices }: Notices): boolean {
  return violations.some((v) => !v.blocked) || devices.some((d) => !isRequest(d));
}

export function noticesReducer(state: Notices, action: NoticeAction): Notices {
  switch (action.type) {
    case "violation": {
      const { notice } = action;
      const others = state.violations.filter(
        (v) => v.exam !== notice.exam || v.student !== notice.student,
      );
      return { ...state, violations: [notice, ...others] };
    }
    case "device": {
      const { notice } = action;
      const current = state.devices.find((d) => d.student === notice.student);
      // Login yang ditolak tidak menggantikan permintaan yang masih menunggu.
      if (current && isRequest(current) && notice.kind === "account_in_use") return state;
      return { ...state, devices: [notice, ...state.devices.filter((d) => d !== current)] };
    }
    case "decided":
      return {
        ...state,
        devices: state.devices.filter((d) => !isRequest(d) || !action.students.includes(d.student)),
      };
    case "system": {
      const { notice } = action;
      const current = state.system.find((s) => s.exam === notice.exam);
      const merged = { ...notice, count: notice.count + (current?.count ?? 0) };
      return { ...state, system: [merged, ...state.system.filter((s) => s !== current)] };
    }
    case "expire": {
      const violations = state.violations.filter(
        (v) => v.blocked || action.now - v.at < VIOLATION_MS,
      );
      const devices = state.devices.filter(
        (d) => isRequest(d) || action.now - d.at < DEVICE_INFO_MS,
      );
      const same =
        violations.length === state.violations.length && devices.length === state.devices.length;
      return same ? state : { ...state, violations, devices };
    }
    case "close_violation":
      return {
        ...state,
        violations: state.violations.filter(
          (v) => v.exam !== action.exam || v.student !== action.student,
        ),
      };
    case "close_violations":
      return { ...state, violations: [] };
    case "close_device":
      return { ...state, devices: state.devices.filter((d) => d.student !== action.student) };
    case "close_devices":
      return { ...state, devices: [] };
    case "close_system":
      return { ...state, system: state.system.filter((s) => s.exam !== action.exam) };
  }
}
