// Saat aplikasi dimuat, sesi dipulihkan lewat `POST /auth/refresh`; gagal → `/login` (FE §8).
import { useEffect, useState } from "react";
import { Navigate, Outlet, useLocation } from "react-router";

import { refreshSession } from "@/shared/lib/api-client";
import { useSession } from "@/shared/lib/session";

import { Loading } from "./Loading";

export function RequireAuth() {
  const token = useSession((s) => s.accessToken);
  const location = useLocation();
  const [tried, setTried] = useState(false);

  useEffect(() => {
    if (token || tried) return;
    void refreshSession().finally(() => setTried(true));
  }, [token, tried]);

  if (token) return <Outlet />;
  if (!tried) return <Loading />;
  return <Navigate to="/login" replace state={{ from: location.pathname }} />;
}
