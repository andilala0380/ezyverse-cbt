import { afterEach, expect, it, vi } from "vitest";

import { listPendingDevices } from "./api";
import { sampleRequest } from "./test-utils";

const GET = vi.hoisted(() => vi.fn());
vi.mock("@/shared/lib/api-client", () => ({ api: { GET } }));

afterEach(() => vi.resetAllMocks());

const page = (statuses: string[], next_cursor: string | null) => ({
  data: { items: statuses.map((status, n) => sampleRequest({ id: `${n}`, status })), next_cursor },
});

it("hanya mengambil permintaan yang menunggu, sampai halaman yang memuat keputusan", async () => {
  GET.mockResolvedValueOnce(page(["pending", "pending"], "c1")).mockResolvedValueOnce(
    page(["pending", "approved"], "c2"),
  );
  expect(await listPendingDevices("e1")).toHaveLength(3);
  expect(GET.mock.calls.map(([, options]) => options.params.query.cursor)).toEqual([
    undefined,
    "c1",
  ]);

  GET.mockResolvedValueOnce(page(["pending"], null));
  expect(await listPendingDevices("e1")).toHaveLength(1);
});
