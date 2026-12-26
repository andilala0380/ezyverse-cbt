import { expect, it } from "vitest";

import { createApiClient } from "./api-client";
import { multipart } from "./import-job";

it("berkas terkirim sebagai multipart lewat klien API, dengan Idempotency-Key", async () => {
  let sent: Request | undefined;
  const api = createApiClient((request) => {
    sent = request;
    return Promise.resolve(
      new Response(JSON.stringify({ job_id: "j1" }), {
        status: 202,
        headers: { "Content-Type": "application/json" },
      }),
    );
  });
  const file = new File(["isi berkas"], "siswa.xlsx");
  const { data } = await api.POST(
    "/api/v1/admin/students/import",
    multipart({ file, key: "0193a000-0000-7000-8000-000000000001" }),
  );
  expect(data?.job_id).toBe("j1");
  expect(sent?.headers.get("Idempotency-Key")).toBe("0193a000-0000-7000-8000-000000000001");
  expect(sent?.headers.get("Content-Type")).toMatch(/^multipart\/form-data; boundary=/);
  // Isi berkas diperiksa E2E: `File` jsdom tidak dikenali `fetch` Node.
  expect(await sent?.text()).toContain('name="file"');
});
