import { describe, expect, it, vi } from "vitest";

vi.mock("virtual:pwa-register/react", () => ({
  useRegisterSW: () => ({ needRefresh: [false], updateServiceWorker: vi.fn() }),
}));

const { appRoutes } = await import("./router");

type RouteLike = { path?: string; children?: RouteLike[] };

function paths(routes: RouteLike[]): string[] {
  return routes.flatMap((r) => [...(r.path ? [r.path] : []), ...paths(r.children ?? [])]);
}

describe("router", () => {
  it("host tenant: /login, /exam, /admin; tanpa /platform", () => {
    const all = paths(appRoutes({ kind: "tenant", build_version: "1" }));
    expect(all).toEqual(expect.arrayContaining(["/login", "/exam/*", "/admin/*"]));
    expect(all).not.toContain("/platform/*");
  });

  it("/platform hanya didaftarkan bila bootstrap.kind = platform (FE §4)", () => {
    const all = paths(appRoutes({ kind: "platform", build_version: "1" }));
    expect(all).toContain("/platform/*");
    expect(all).not.toContain("/exam/*");
    expect(all).not.toContain("/admin/*");
  });

  it("host pendaftaran hanya /daftar", () => {
    const all = paths(appRoutes({ kind: "signup", build_version: "1" }));
    expect(all).toContain("/daftar");
    expect(all).not.toContain("/login");
  });
});
