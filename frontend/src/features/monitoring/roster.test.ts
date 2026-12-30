import { describe, expect, it } from "vitest";

import type { Participant } from "./api";
import { applyEvent, classOptions, select, STATUSES, toRoster, type Roster } from "./roster";
import { sampleParticipant, sampleResponse } from "./test-utils";

const DEADLINE = "2026-12-29T03:00:00Z";

function rosterOf(...participants: Participant[]): Roster {
  return toRoster(sampleResponse(participants));
}

const status = (student: string, value: string, participant: string | null = "p1") => ({
  type: "participant_status",
  data: { exam_id: "e1", student_id: student, participant_id: participant, status: value },
});

describe("applyEvent (PRD 7.3, ADR-0024..0026)", () => {
  const waiting = sampleParticipant({ student_id: "s1" });
  const working = sampleParticipant({
    student_id: "s2",
    participant_id: "p2",
    status: "berlangsung",
    deadline: DEADLINE,
    answered: 3,
  });

  it("masuk dan keluar sebelum mulai cukup dari event", () => {
    const first = applyEvent(rosterOf(waiting, working), status("s1", "sudah_login", null));
    expect(first.applied).toBeUndefined();
    expect(first.roster.participants.map((p) => p.status)).toEqual(["sudah_login", "berlangsung"]);
    // Baris lain tidak digambar ulang.
    expect(first.roster.participants[1]).toBe(working);
    const back = applyEvent(first.roster, status("s1", "terjadwal", null));
    expect(back.roster.participants[0]?.status).toBe("terjadwal");
  });

  it("siswa mulai: status berubah seketika, tenggatnya dimuat ulang", () => {
    const { roster, applied } = applyEvent(rosterOf(waiting), status("s1", "berlangsung"));
    expect(roster.participants[0]).toMatchObject({ status: "berlangsung", participant_id: "p1" });
    expect(applied).toBe("reload");
  });

  it("diblokir tetap bertenggat; selesai menghapus tenggat, keduanya tanpa muat ulang", () => {
    const blocked = applyEvent(rosterOf(working), status("s2", "diblokir", "p2"));
    expect(blocked.applied).toBeUndefined();
    expect(blocked.roster.participants[0]).toMatchObject({
      status: "diblokir",
      deadline: DEADLINE,
      answered: 3,
    });
    const done = applyEvent(blocked.roster, status("s2", "selesai", "p2"));
    expect(done.applied).toBeUndefined();
    expect(done.roster.participants[0]).toMatchObject({ status: "selesai", deadline: null });
  });

  it.each(["diblokir", "selesai"])("%s lalu mengerjakan lagi: strike mulai dari 0", (from) => {
    const row = sampleParticipant({ participant_id: "p1", status: from, strikes: 5 });
    const { roster } = applyEvent(rosterOf(row), status("s1", "berlangsung"));
    expect(roster.participants[0]?.strikes).toBe(0);
    // Siswa yang dikeluarkan lalu melanjutkan tetap membawa strike-nya (ADR-0031).
    const kicked = applyEvent(
      rosterOf({ ...row, status: "terjadwal" }),
      status("s1", "berlangsung"),
    );
    expect(kicked.roster.participants[0]?.strikes).toBe(5);
  });

  it("progres, pelanggaran, dan indikasi fokus memakai angka mutlak dari event", () => {
    let roster = rosterOf(waiting, working);
    const apply = (type: string, data: object) => {
      const result = applyEvent(roster, { type, data });
      expect(result.applied).toBeUndefined();
      roster = result.roster;
    };
    apply("progress_batch", {
      exam_id: "e1",
      participants: [{ participant_id: "p2", student_id: "s2", answered: 0, doubtful: 2 }],
    });
    apply("violation", { student_id: "s2", participant_id: "p2", type: "tab_hidden", strikes: 4 });
    apply("focus_indicator", { student_id: "s2", type: "render_stalled", count: 7 });
    expect(roster.participants[1]).toMatchObject({
      answered: 0,
      doubtful: 2,
      strikes: 4,
      focus_indicators: 7,
      deadline: DEADLINE,
    });
    expect(roster.participants[0]).toBe(waiting);
  });

  it("siswa yang tidak ada di daftar meminta muat ulang; event lain diabaikan", () => {
    const roster = rosterOf(working);
    expect(applyEvent(roster, status("s9", "terjadwal")).applied).toBe("reload");
    const mixed = applyEvent(roster, {
      type: "progress_batch",
      data: {
        participants: [
          { student_id: "s2", answered: 5, doubtful: 0 },
          { student_id: "s9", answered: 1, doubtful: 0 },
        ],
      },
    });
    expect(mixed.applied).toBe("reload");
    expect(mixed.roster.participants[0]?.answered).toBe(5);
    for (const type of ["device_event", "system_notice", "belum_dikenal"]) {
      expect(applyEvent(roster, { type, data: {} })).toEqual({ roster, applied: undefined });
    }
  });
});

describe("select (PRC-01, ADR-0025)", () => {
  const rows = STATUSES.flatMap((value, i) =>
    ["X-1", "X-2"].flatMap((name, c) =>
      Array.from({ length: i + c }, (_, n) =>
        sampleParticipant({
          student_id: `${value}-${name}-${n}`,
          name: `Siswa ${value} ${n}`,
          username: `akun-${name}-${n}`,
          nisn: n === 0 ? `00${i}${c}` : null,
          class_id: name,
          class_name: name,
          status: value,
        }),
      ),
    ),
  );

  it("angka setiap kartu sama dengan jumlah baris saat kartu itu dipilih", () => {
    for (const classId of [null, "X-1", "X-2"]) {
      for (const search of ["", "AKUN-x-2", "selesai", "0041", "tidak ada"]) {
        const whole = select(rows, { status: null, classId, search });
        expect(whole.summary.total).toBe(whole.rows.length);
        let total = 0;
        for (const status of STATUSES) {
          const { rows: found, summary } = select(rows, { status, classId, search });
          expect(summary).toEqual(whole.summary);
          expect(found).toHaveLength(whole.summary[status]);
          expect(found.every((row) => row.status === status)).toBe(true);
          total += found.length;
        }
        expect(total).toBe(whole.summary.total);
      }
    }
  });

  it("mencari nama, NISN, atau nama pengguna tanpa membedakan huruf besar", () => {
    const names = (search: string) =>
      select(rows, { status: null, classId: null, search }).rows.map((row) => row.student_id);
    expect(names("  SISWA selesai 4 ")).toEqual(["selesai-X-2-4"]);
    expect(names("0041")).toEqual(["selesai-X-2-0"]);
    expect(names("akun-X-2-4")).toEqual(["selesai-X-2-4"]);
  });

  it("pilihan kelas berasal dari daftar, tanpa duplikat", () => {
    expect(classOptions([...rows].reverse())).toEqual([
      { value: "X-2", label: "X-2" },
      { value: "X-1", label: "X-1" },
    ]);
  });
});
