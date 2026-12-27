import { describe, expect, it } from "vitest";

import type { StudentExam } from "./api";
import { actionOf, inTab, isMissed, nextBoundary, tabOf } from "./tabs";

const NOW = Date.parse("2026-12-23T03:00:00Z");
const hours = (h: number) => new Date(NOW + h * 3_600_000).toISOString();

function exam(over: Partial<StudentExam> = {}): StudentExam {
  return {
    id: "e1",
    title: "PSAT Bahasa Inggris",
    subject_name: "Bahasa Inggris",
    exam_type_name: "PSAT",
    duration_minutes: 90,
    question_count: 40,
    session_slot_name: "Sesi 1",
    starts_at: hours(-1),
    ends_at: hours(1),
    status: "terjadwal",
    final_score: null,
    token: null,
    ...over,
  };
}

describe("tab dan tombol ujian siswa (Q-133 a)", () => {
  it("terjadwal: tersedia selama jendela belum tutup, terlewat setelahnya", () => {
    const open = exam();
    const soon = exam({ starts_at: hours(2), ends_at: hours(4) });
    const missed = exam({ starts_at: hours(-4), ends_at: hours(-2) });
    expect(tabOf(open, NOW)).toBe("available");
    expect(actionOf(open, NOW)).toBe("start");
    expect(tabOf(soon, NOW)).toBe("available");
    expect(actionOf(soon, NOW)).toBe("not_open");
    expect(tabOf(missed, NOW)).toBeNull();
    expect(isMissed(missed, NOW)).toBe(true);
    expect(actionOf(missed, NOW)).toBe("none");
    expect(inTab(missed, "all", NOW)).toBe(true);
    expect(inTab(missed, "available", NOW)).toBe(false);
  });

  it("berlangsung dan diblokir di tab Berlangsung; selesai di tab Selesai", () => {
    expect(tabOf(exam({ status: "berlangsung" }), NOW)).toBe("ongoing");
    expect(actionOf(exam({ status: "berlangsung" }), NOW)).toBe("resume");
    expect(tabOf(exam({ status: "diblokir" }), NOW)).toBe("ongoing");
    expect(actionOf(exam({ status: "diblokir" }), NOW)).toBe("none");
    const done = exam({ status: "selesai", starts_at: hours(-4), ends_at: hours(-2) });
    expect(tabOf(done, NOW)).toBe("finished");
    expect(isMissed(done, NOW)).toBe(false);
    expect(actionOf(done, NOW)).toBe("none");
  });

  it("batas jendela berikutnya untuk memuat ulang daftar", () => {
    const items = [
      exam({ starts_at: hours(-1), ends_at: hours(3) }),
      exam({ starts_at: hours(2), ends_at: hours(5) }),
    ];
    expect(nextBoundary(items, NOW)).toBe(Date.parse(hours(2)));
    expect(nextBoundary([exam({ starts_at: hours(-3), ends_at: hours(-2) })], NOW)).toBeNull();
  });
});
