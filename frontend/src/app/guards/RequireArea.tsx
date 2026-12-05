import { Navigate, Outlet } from "react-router";

import { useSession } from "@/shared/lib/session";

import { areaOfRole, type TenantArea } from "./areas";

/** Pengguna di area yang bukan miliknya dialihkan ke area perannya. */
export function RequireArea({ area }: { area: TenantArea }) {
  const role = useSession((s) => s.user?.role);
  if (!role) return <Navigate to="/login" replace />;
  const own = areaOfRole(role);
  return own === area ? <Outlet /> : <Navigate to={`/${own}`} replace />;
}
