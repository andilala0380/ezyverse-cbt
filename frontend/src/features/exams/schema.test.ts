import { describe, expect, it } from "vitest";

import type { Exam } from "./api";
import {
  EMPTY_EXAM,
  examBody,
  examSchema,
  formPath,
  formValues,
  isFormPath,
  tabOf,
} from "./schema";

const exam: Exam = {
  id: "e1",
  title: "PTS Matematika",
  subject_id: "s1",
  exam_type_id: "t1",
  package_id: "p1",
  duration_minutes: 90,
  kkm: 75,
  shuffle_questions: true,
  shuffle_options: false,
  show_score: false,
  hide_token: true,
  token: "123456",
  question_count: 40,
  session_windows: [
    {
      session_slot_id: "slot1",
      session_slot_name: "Sesi 1",
      starts_at: "2027-01-04T01:00:00Z",
      ends_at: "2027-01-04T02:30:00Z",
    },
  ],
  class_ids: ["c1", "c2"],
  religion_filter: "Islam",
  late_cut: true,
  created_by: "u1",
  created_at: "2026-12-24T00:00:00Z",
  updated_at: "2026-12-24T00:00:00Z",
};

describe("form ujian (PRD EXM-01..08, Q-139)", () => {
  it("nilai form dari ujian: jam di zona tenant, Tampil Token = kebalikan hide_token", () => {
    const values = formValues(exam, "Asia/Jakarta");
    expect(values).toMatchObject({
      duration_minutes: "90",
      kkm: "75",
      show_token: false,
      religion_mode: "specific",
      religion: "Islam",
      session_windows: [
        { session_slot_id: "slot1", starts_at: "2027-01-04T08:00", ends_at: "2027-01-04T09:30" },
      ],
    });
  });

  it("body PUT kembali ke bentuk API; POST tidak membawa regenerate_token", () => {
    const values = { ...formValues(exam, "Asia/Jakarta"), regenerate_token: true };
    const put = examBody(values, "Asia/Jakarta", true);
    expect(put).toMatchObject({
      duration_minutes: 90,
      kkm: 75,
      hide_token: true,
      religion_filter: "Islam",
      regenerate_token: true,
      session_windows: [
        {
          session_slot_id: "slot1",
          starts_at: "2027-01-04T08:00:00+07:00",
          ends_at: "2027-01-04T09:30:00+07:00",
        },
      ],
    });
    const post = examBody({ ...values, religion_mode: "all" }, "Asia/Jakarta", false);
    expect(post).not.toHaveProperty("regenerate_token");
    expect(post.religion_filter).toBeNull();
  });

  it("aturan skema: wajib, rentang, urutan jam, sesi ganda, agama khusus", () => {
    const result = examSchema.safeParse({
      ...EMPTY_EXAM,
      title: "A",
      subject_id: "s1",
      exam_type_id: "t1",
      package_id: "p1",
      duration_minutes: "1441",
      kkm: "101",
      religion_mode: "specific",
      session_windows: [
        { session_slot_id: "slot1", starts_at: "2027-01-04T08:00", ends_at: "2027-01-04T07:00" },
        { session_slot_id: "slot1", starts_at: "2027-01-04T08:00", ends_at: "2027-01-04T09:00" },
      ],
    });
    expect(result.success).toBe(false);
    const issues = result.error?.issues.map((issue) => `${issue.path.join(".")}:${issue.message}`);
    expect(issues).toEqual(
      expect.arrayContaining([
        "duration_minutes:invalid",
        "kkm:invalid",
        "session_windows.0.ends_at:invalid",
        "session_windows.1.session_slot_id:duplicate",
        "religion:required",
      ]),
    );
  });

  it("nama field galat server dipetakan ke field form dan tabnya", () => {
    expect(formPath("session_windows[1].ends_at")).toBe("session_windows.1.ends_at");
    expect(formPath("class_ids[2]")).toBe("class_ids");
    expect(formPath("religion_filter")).toBe("religion");
    expect(isFormPath(formPath("session_windows[1].ends_at"))).toBe(true);
    expect(isFormPath("cursor")).toBe(false);
    expect(tabOf("package_id")).toBe("info");
    expect(tabOf("session_windows.1.ends_at")).toBe("schedule");
    expect(tabOf("religion")).toBe("schedule");
  });
});
