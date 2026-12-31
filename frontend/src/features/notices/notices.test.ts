import { describe, expect, it } from "vitest";

import { deviceEvent, systemEvent, violationEvent } from "./test-utils";
import { hasExpiring, NO_NOTICES, noticesReducer, readEvent, rings, type Notices } from "./notices";

/** Menerapkan event berurutan; `at` naik satu per event. */
function after(events: { type: string; data: unknown }[], from: Notices = NO_NOTICES): Notices {
  return events.reduce((state, event, at) => {
    const incoming = readEvent(event, at);
    return incoming ? noticesReducer(state, incoming) : state;
  }, from);
}
const students = (rows: readonly { student: string }[]) => rows.map((row) => row.student);
const decided = (...ids: string[]) => ({
  type: "device_event",
  data: { kind: "decided", exam_id: "e1", student_ids: ids },
});

describe("kartu pelanggaran (PRD NTF-01)", () => {
  it("satu per siswa per ujian, yang terakhir di depan", () => {
    const { violations } = after([
      violationEvent(),
      violationEvent({ student_id: "s2" }),
      violationEvent({ exam_id: "e2" }),
      violationEvent({ strikes: 2 }),
    ]);
    expect(violations.map((v) => [v.exam, v.student, v.strikes])).toEqual([
      ["e1", "s1", 2],
      ["e2", "s1", 1],
      ["e1", "s2", 1],
    ]);
  });

  it("hilang setelah 7 detik kecuali siswanya diblokir", () => {
    const state = after([violationEvent({ blocked: true }), violationEvent({ student_id: "s2" })]);
    expect(noticesReducer(state, { type: "expire", now: 7_000 })).toBe(state);
    const later = noticesReducer(state, { type: "expire", now: 7_001 });
    expect(students(later.violations)).toEqual(["s1"]);
    expect(hasExpiring(state)).toBe(true);
    expect(hasExpiring(later)).toBe(false);
  });

  it("ditutup satu atau semua", () => {
    const state = after([violationEvent(), violationEvent({ exam_id: "e2" })]);
    const one = noticesReducer(state, { type: "close_violation", exam: "e2", student: "s1" });
    expect(one.violations.map((v) => v.exam)).toEqual(["e1"]);
    expect(noticesReducer(state, { type: "close_violations" }).violations).toEqual([]);
  });
});

describe("kartu perangkat (PRD NTF-03, ADR-0033)", () => {
  it("satu baris per siswa; percobaan berulang memperbarui barisnya", () => {
    const { devices } = after([
      deviceEvent("account_in_use"),
      deviceEvent("account_in_use", { student_id: "s2" }),
      deviceEvent("account_in_use", { device_label: "Firefox · Windows" }),
    ]);
    expect(devices.map((d) => [d.student, d.device])).toEqual([
      ["s1", "Firefox · Windows"],
      ["s2", "Chrome · Android"],
    ]);
  });

  it("permintaan yang menunggu hanya berubah oleh keputusan, pindah perangkat, atau permintaan baru", () => {
    const waiting = after([deviceEvent("reset_requested")]);
    expect(after([deviceEvent("account_in_use")], waiting)).toBe(waiting);
    expect(after([deviceEvent("approval_requested")], waiting).devices[0]?.kind).toBe(
      "approval_requested",
    );
    expect(after([deviceEvent("switched")], waiting).devices[0]?.kind).toBe("switched");
    expect(after([decided("s1", "s9")], waiting).devices).toEqual([]);
  });

  it("keputusan tidak menghapus info siswa itu maupun permintaan siswa lain", () => {
    const state = after([
      deviceEvent("switched"),
      deviceEvent("reset_requested", { student_id: "s2" }),
      decided("s1"),
    ]);
    expect(students(state.devices)).toEqual(["s2", "s1"]);
  });

  it("info hilang setelah 20 detik, permintaan bertahan", () => {
    const state = after([
      deviceEvent("switched"),
      deviceEvent("reset_requested", { student_id: "s2" }),
    ]);
    expect(noticesReducer(state, { type: "expire", now: 19_999 })).toBe(state);
    const later = noticesReducer(state, { type: "expire", now: 1_000_000 });
    expect(students(later.devices)).toEqual(["s2"]);
    expect(
      students(noticesReducer(state, { type: "close_device", student: "s2" }).devices),
    ).toEqual(["s1"]);
    expect(noticesReducer(state, { type: "close_devices" }).devices).toEqual([]);
  });
});

it("Tindakan Sistem dijumlah per ujian selama kartunya terbuka (PRD NTF-04)", () => {
  const state = after([systemEvent(180), systemEvent(3, "e2"), systemEvent(8)]);
  expect(state.system.map((s) => [s.exam, s.count])).toEqual([
    ["e1", 188],
    ["e2", 3],
  ]);
  expect(hasExpiring(state)).toBe(false);
  const closed = noticesReducer(state, { type: "close_system", exam: "e1" });
  expect(after([systemEvent(2)], closed).system[0]?.count).toBe(2);
});

it("hanya pelanggaran, login ditolak, dan permintaan izin yang berbunyi", () => {
  const heard = [
    violationEvent(),
    deviceEvent("account_in_use"),
    deviceEvent("approval_requested"),
    deviceEvent("reset_requested"),
    deviceEvent("switched"),
    decided("s1"),
    systemEvent(1),
  ].map((event) => {
    const incoming = readEvent(event, 0);
    return incoming !== null && rings(incoming);
  });
  expect(heard).toEqual([true, true, true, true, false, false, false]);
});

it("event lain dan jenis yang belum dikenal diabaikan", () => {
  for (const event of [
    { type: "participant_status", data: {} },
    deviceEvent("belum_dikenal"),
    { type: "system_notice", data: { kind: "belum_dikenal" } },
  ]) {
    expect(readEvent(event, 0)).toBeNull();
  }
});
