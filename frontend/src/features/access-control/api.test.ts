import { expect, it, vi } from "vitest";

import { listStaff } from "./api";

const GET = vi.hoisted(() => vi.fn());
vi.mock("@/shared/lib/api-client", () => ({ api: { GET } }));

it("daftar staf diambil 100 per halaman, batas atas server (Q-142)", async () => {
  GET.mockResolvedValueOnce({ data: { items: [{ id: "u1" }], next_cursor: "k2" } });
  GET.mockResolvedValueOnce({ data: { items: [{ id: "u2" }], next_cursor: null } });
  expect(await listStaff()).toEqual([{ id: "u1" }, { id: "u2" }]);
  expect(GET.mock.calls.map(([path, init]) => [path, init.params.query])).toEqual([
    ["/api/v1/admin/system-users", { cursor: undefined, limit: "100" }],
    ["/api/v1/admin/system-users", { cursor: "k2", limit: "100" }],
  ]);
});
