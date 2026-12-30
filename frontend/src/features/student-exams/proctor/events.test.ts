import { describe, expect, it } from "vitest";

import { proctorEvent } from "./events";

describe("event pengawas untuk siswa (PRD 7.3)", () => {
  it("membaca bentuk data ADR-0028 s.d. ADR-0031 dan Q-171", () => {
    const warning = { id: "w1", message: "Tenang", sent_at: "2026-12-30T01:00:00Z" };
    expect(proctorEvent({ type: "proctor_warning", data: { exam_id: "e1", ...warning } })).toEqual({
      type: "proctor_warning",
      examId: "e1",
      warning,
    });
    expect(
      proctorEvent({ type: "time_extension", data: { exam_id: "e1", minutes: 10, reason: "" } }),
    ).toEqual({ type: "time_extension", examId: "e1", minutes: 10, reason: "" });
    for (const [reason, timeOver] of [
      ["time_over", true],
      [null, false],
    ]) {
      expect(proctorEvent({ type: "force_submitted", data: { exam_id: "e1", reason } })).toEqual({
        type: "force_submitted",
        examId: "e1",
        timeOver,
      });
    }
    for (const type of ["unblocked", "reopened"]) {
      expect(proctorEvent({ type, data: { exam_id: "e1" } })).toEqual({ type, examId: "e1" });
    }
  });

  it("mengabaikan event lain dan data yang tidak lengkap", () => {
    expect(proctorEvent({ type: "kick", data: { exam_id: "e1" } })).toBeNull();
    expect(proctorEvent({ type: "unblocked", data: null })).toBeNull();
    expect(proctorEvent({ type: "unblocked", data: {} })).toBeNull();
    expect(proctorEvent({ type: "time_extension", data: { exam_id: "e1" } })).toBeNull();
    expect(proctorEvent({ type: "proctor_warning", data: { exam_id: "e1", id: "w" } })).toBeNull();
  });
});
