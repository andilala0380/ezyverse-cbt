import { describe, expect, it } from "vitest";

import { ACTIONS, applicable, extendSchema, permitted, reopenSchema, warnSchema } from "./actions";
import { sampleParticipant } from "./test-utils";

const all = permitted(new Set(ACTIONS.map((action) => `participants:${action}`)));

describe("aksi pengawas (PRD PRC-03..08)", () => {
  it.each([
    ["berlangsung", ["warn", "extend_time", "force_submit", "kick"]],
    ["diblokir", ["warn", "extend_time", "unblock", "force_submit", "kick"]],
    ["selesai", ["reopen"]],
    // Dikeluarkan, atau sudah masuk lagi tetapi belum melanjutkan.
    ["terjadwal", ["extend_time"]],
    ["sudah_login", ["extend_time"]],
  ])("status %s", (status, actions) => {
    expect(applicable(all, sampleParticipant({ participant_id: "p1", status }))).toEqual(actions);
  });

  it("tanpa izin atau tanpa ID peserta tidak ada aksi", () => {
    expect(permitted(null)).toEqual([]);
    expect(permitted(new Set(["participants:warn", "exams:monitor"]))).toEqual(["warn"]);
    expect(applicable(all, sampleParticipant())).toEqual([]);
  });

  it("batas isian sama dengan server", () => {
    const minutes = (schema: typeof extendSchema | typeof reopenSchema, value: string) =>
      schema.safeParse({ minutes: value, reason: "" }).success;
    expect(["0", "1", " 120 ", "121", "1,5", ""].map((v) => minutes(extendSchema, v))).toEqual([
      false,
      true,
      true,
      false,
      false,
      false,
    ]);
    expect(["0", "121"].map((v) => minutes(reopenSchema, v))).toEqual([true, false]);
    const message = (text: string) => warnSchema.safeParse({ message: text }).success;
    // Emoji dihitung satu karakter, seperti di server.
    expect(["  ", "a", "😀".repeat(300), "a".repeat(301)].map(message)).toEqual([
      false,
      true,
      true,
      false,
    ]);
  });
});
