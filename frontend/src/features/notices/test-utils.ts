// Event sintetis dengan bentuk dari server (ADR-0033).
import type { ServerEvent } from "@/shared/lib/realtime";

export function violationEvent(over: Record<string, unknown> = {}): ServerEvent {
  return {
    type: "violation",
    data: {
      exam_id: "e1",
      participant_id: "p1",
      student_id: "s1",
      student_name: "Ani Lestari",
      class_name: "X-1",
      exam_title: "PAS Matematika",
      type: "tab_hidden",
      strikes: 1,
      strike_limit: 5,
      blocked: false,
      ...over,
    },
  };
}

export function deviceEvent(kind: string, over: Record<string, unknown> = {}): ServerEvent {
  return {
    type: "device_event",
    data: {
      kind,
      student_id: "s1",
      student_name: "Ani Lestari",
      class_name: "X-1",
      exam_id: "e1",
      participant_id: "p1",
      device_label: "Chrome · Android",
      previous_device_label: null,
      ...over,
    },
  };
}

export function systemEvent(count: number, exam = "e1"): ServerEvent {
  return {
    type: "system_notice",
    data: { kind: "auto_submit", exam_id: exam, exam_title: "PAS Matematika", count },
  };
}
