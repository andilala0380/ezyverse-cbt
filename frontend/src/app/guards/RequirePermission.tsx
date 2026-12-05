import { Outlet } from "react-router";

import { ForbiddenPage } from "@/areas/public/StatusPages";
import { useCan } from "@/shared/lib/authz";

/** Rute yang butuh izin (FE §9). Server tetap memeriksa setiap aksi. */
export function RequirePermission({ perm }: { perm: string }) {
  return useCan(perm) ? <Outlet /> : <ForbiddenPage />;
}
