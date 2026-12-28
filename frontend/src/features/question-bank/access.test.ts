import { describe, expect, it } from "vitest";

import { packageAccess } from "./access";

const ALL = () => true;
const pkg = { owner_id: "guru", locked: false, shares: [{ user_id: "teman", mode: "view" }] };

describe("tindakan paket (Q-125, Q-135, Q-154)", () => {
  it("pemilik dan cabang kurikulum boleh mengubah; penerima berbagi hanya melihat", () => {
    expect(packageAccess(pkg, "guru", ALL)).toMatchObject({ edit: true, shared: false });
    expect(packageAccess(pkg, "admin", ALL)).toMatchObject({ edit: true, manage: true });
    expect(packageAccess(pkg, "teman", ALL)).toEqual({
      manage: false,
      remove: false,
      edit: false,
      removeQuestions: false,
      copy: false,
      shared: true,
    });
  });

  it("mode salin mengizinkan salin, bukan ubah", () => {
    const copyable = { ...pkg, shares: [{ user_id: "teman", mode: "copy" }] };
    expect(packageAccess(copyable, "teman", ALL)).toMatchObject({ copy: true, edit: false });
  });

  it("paket terkunci: soal tidak dapat diubah, nama dan salin tetap boleh", () => {
    expect(packageAccess({ ...pkg, locked: true }, "guru", ALL)).toMatchObject({
      edit: false,
      removeQuestions: false,
      manage: true,
      copy: true,
    });
  });

  it("izin yang tidak dimiliki tidak ditawarkan", () => {
    const viewer = (permission: string) => permission === "questions:view";
    expect(packageAccess(pkg, "guru", viewer)).toMatchObject({
      manage: false,
      edit: false,
      copy: false,
    });
  });
});
