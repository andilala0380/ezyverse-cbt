import { Navigate } from "react-router";

import { useSession } from "@/shared/lib/session";

import { areaOfRole } from "./areas";

export function HomeRedirect() {
  const role = useSession((s) => s.user?.role);
  return <Navigate to={role ? `/${areaOfRole(role)}` : "/login"} replace />;
}
