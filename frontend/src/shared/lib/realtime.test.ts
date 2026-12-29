import { describe, expect, it } from "vitest";

import { sessionAction, wsCodec } from "./realtime";

const SID = "0193a000-0000-7000-8000-00000000c001";

describe("codec realtime (Q-044)", () => {
  it("frame klien memakai amplop {type, topic}", () => {
    expect(JSON.parse(wsCodec.encode({ kind: "ping" }))).toEqual({ type: "ping" });
    expect(JSON.parse(wsCodec.encode({ kind: "subscribe", topic: "staff" }))).toEqual({
      type: "subscribe",
      topic: "staff",
    });
    expect(JSON.parse(wsCodec.encode({ kind: "unsubscribe", topic: "staff" }))).toEqual({
      type: "unsubscribe",
      topic: "staff",
    });
  });

  it("event server menjadi {topic, seq, event}", () => {
    const raw = JSON.stringify({
      type: "force_logout",
      tenant_id: "t",
      topic: "user:u1",
      seq: 4,
      at: "2026-12-01T08:15:02.120Z",
      data: { session_id: SID },
    });
    expect(wsCodec.decode(raw)).toEqual({
      kind: "event",
      topic: "user:u1",
      seq: 4,
      event: { type: "force_logout", data: { session_id: SID } },
    });
  });

  it("progress_batch membawa seq null (ADR-0026)", () => {
    const data = { exam_id: "e1", participants: [] };
    const raw = JSON.stringify({ type: "progress_batch", topic: "exam:e1:staff", seq: null, data });
    expect(wsCodec.decode(raw)).toEqual({
      kind: "event",
      topic: "exam:e1:staff",
      seq: null,
      event: { type: "progress_batch", data },
    });
  });

  it("balasan langganan (Q-088, Q-159)", () => {
    expect(wsCodec.decode('{"type":"subscribed","topic":"x","at":"","data":{}}')).toEqual({
      kind: "subscribed",
      topic: "x",
    });
    expect(wsCodec.decode('{"type":"error","topic":"x","data":{"code":"forbidden"}}')).toEqual({
      kind: "rejected",
      topic: "x",
    });
    expect(
      wsCodec.decode('{"type":"error","topic":null,"data":{"code":"validation_failed"}}'),
    ).toBeNull();
  });

  it("reconnect_hint dikenali; teks rusak diabaikan", () => {
    expect(wsCodec.decode('{"type":"reconnect_hint","topic":null,"seq":null,"data":{}}')).toEqual({
      kind: "reconnect_hint",
    });
    expect(wsCodec.decode("bukan json")).toBeNull();
    expect(wsCodec.decode("[]")).toBeNull();
  });
});

describe("sessionAction (FE §8, §9)", () => {
  const logout = (sessionId: unknown) => ({
    type: "force_logout",
    data: { session_id: sessionId },
  });

  it("force_logout hanya untuk sesi ini", () => {
    expect(sessionAction(logout(SID), SID)).toBe("force_logout");
    expect(sessionAction(logout("sesi-lain"), SID)).toBeNull();
    expect(sessionAction(logout(SID), null)).toBeNull();
    expect(sessionAction({ type: "force_logout", data: null }, SID)).toBeNull();
  });

  it("kick dan authz_changed; event lain diabaikan", () => {
    expect(sessionAction({ type: "kick", data: {} }, SID)).toBe("kick");
    expect(sessionAction({ type: "authz_changed", data: {} }, SID)).toBe("authz_changed");
    expect(sessionAction({ type: "time_extension", data: {} }, SID)).toBeNull();
  });
});
