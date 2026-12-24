import { describe, expect, it } from "vitest";

import { assignSchema, EMPTY_ASSIGN, formField, scopeBody } from "./schema";

describe("skema penugasan bercakupan (Q-140)", () => {
  it("body `scope` hanya memuat rujukan jenisnya", () => {
    const values = {
      ...EMPTY_ASSIGN,
      exam_id: "e1",
      session_slot_id: "slot1",
      room_id: "r1",
      class_id: "c1",
    };
    expect(scopeBody({ ...values, scope_type: "tenant" })).toEqual({ type: "tenant" });
    expect(scopeBody({ ...values, scope_type: "exam_session" })).toEqual({
      type: "exam_session",
      exam_id: "e1",
      session_slot_id: "slot1",
    });
    expect(scopeBody({ ...values, scope_type: "class" })).toEqual({
      type: "class",
      class_id: "c1",
    });
  });

  it("rujukan wajib per jenis cakupan, dan nama field server dipetakan", () => {
    const base = { ...EMPTY_ASSIGN, user_id: "u1", role_id: "r1" };
    expect(assignSchema.safeParse(base).success).toBe(true);
    const room = assignSchema.safeParse({ ...base, scope_type: "exam_room", exam_id: "e1" });
    expect(room.success).toBe(false);
    expect(room.error?.issues.map((issue) => [issue.path.join("."), issue.message])).toEqual([
      ["room_id", "required"],
    ]);
    expect(formField("scope.room_id")).toBe("room_id");
    expect(formField("valid_until")).toBe("valid_until");
  });
});
