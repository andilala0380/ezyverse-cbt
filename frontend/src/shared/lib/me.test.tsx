import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { act, renderHook, waitFor } from "@testing-library/react";
import type { ReactNode } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";

import { ME_KEY, useMe, useSetSessionRoles } from "./me";
import { useSession } from "./session";

const api = vi.hoisted(() => ({ GET: vi.fn(), PUT: vi.fn() }));
vi.mock("@/shared/lib/api-client", () => ({ api }));

const me = (keys: string[]) => ({
  data: {
    user: { id: "u1", username: "guru1", role: "guru" },
    roles: [],
    role_switch_required: false,
    permissions: keys.map((key) => ({ key, scopes: [] })),
  },
});

afterEach(() => {
  useSession.getState().clear();
  api.GET.mockReset();
  api.PUT.mockReset();
});

describe("ganti peran (FE §9)", () => {
  it("PUT /auth/session/roles lalu me dimuat ulang dan cache lain dibuang", async () => {
    const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    const wrapper = ({ children }: { children: ReactNode }) => (
      <QueryClientProvider client={client}>{children}</QueryClientProvider>
    );
    api.GET.mockResolvedValueOnce(me(["master:view"]));
    api.GET.mockResolvedValueOnce(me(["exams:view"]));
    api.PUT.mockResolvedValue({ data: { roles: [], role_switch_required: false } });
    client.setQueryData(["exams"], ["data lama"]);

    const { result } = renderHook(() => ({ me: useMe(), set: useSetSessionRoles() }), { wrapper });
    await waitFor(() => expect(result.current.me.data).toBeDefined());
    expect(useSession.getState().permissions?.has("master:view")).toBe(true);

    await act(() => result.current.set.mutateAsync(["r2"]));
    expect(api.PUT).toHaveBeenCalledWith("/api/v1/auth/session/roles", {
      body: { role_ids: ["r2"] },
    });
    expect(useSession.getState().permissions?.has("exams:view")).toBe(true);
    expect(useSession.getState().permissions?.has("master:view")).toBe(false);
    expect(client.getQueryData(["exams"])).toBeUndefined();
    expect(client.getQueryData(ME_KEY)).toBeDefined();
  });
});
