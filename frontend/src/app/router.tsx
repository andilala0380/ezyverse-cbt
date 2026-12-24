// Router tiga area (FE §3, §4). Setiap area dimuat dengan `React.lazy`; area `/platform` hanya
// didaftarkan bila `bootstrap.kind` = `platform`, bukan dari host yang ditanam di kode.
import { lazy, Suspense, type ReactNode } from "react";
import { createBrowserRouter, Navigate, Outlet } from "react-router";

import { NotFoundPage } from "@/areas/public/StatusPages";
import type { Bootstrap } from "@/app/bootstrap";
import { PwaUpdatePrompt } from "@/app/pwa";
import { HomeRedirect } from "@/app/guards/HomeRedirect";
import { Loading } from "@/app/guards/Loading";
import { RequireArea } from "@/app/guards/RequireArea";
import { RequireAuth } from "@/app/guards/RequireAuth";
import { SessionScope } from "@/app/guards/SessionScope";

const LoginPage = lazy(() => import("@/areas/public/LoginPage"));
const ImpersonatePage = lazy(() => import("@/areas/public/ImpersonatePage"));
const SignupPage = lazy(() => import("@/areas/public/SignupPage"));
const ExamArea = lazy(() => import("@/areas/exam"));
const AdminArea = lazy(() => import("@/areas/admin"));
const PlatformArea = lazy(() => import("@/areas/platform"));

function lazyPage(node: ReactNode) {
  return <Suspense fallback={<Loading />}>{node}</Suspense>;
}

function Root() {
  return (
    <>
      <PwaUpdatePrompt />
      <Outlet />
    </>
  );
}

export function appRoutes(bootstrap: Bootstrap) {
  const tenantName = bootstrap.tenant?.name ?? "";
  // Zona waktu tenant untuk tanggal dan jam (FE §14); host tenant selalu membawa `tenant`.
  const timeZone = bootstrap.tenant?.timezone;
  const byKind = {
    tenant: [
      { path: "/login", element: lazyPage(<LoginPage />) },
      {
        // Serah token impersonasi dari konsol (PLT-04, Q-107); di luar `RequireAuth`.
        path: "/impersonate",
        element: lazyPage(<ImpersonatePage consoleHost={bootstrap.console_host ?? null} />),
      },
      {
        element: <RequireAuth />,
        children: [
          {
            // `me`, realtime, dan sesi yang diakhiri server (FE §8, §9); rute auth hanya di host tenant.
            element: <SessionScope />,
            children: [
              { index: true, element: <HomeRedirect /> },
              {
                element: <RequireArea area="exam" />,
                children: [
                  {
                    path: "/exam/*",
                    element: lazyPage(<ExamArea title={tenantName} timeZone={timeZone} />),
                  },
                ],
              },
              {
                element: <RequireArea area="admin" />,
                children: [
                  {
                    path: "/admin/*",
                    element: lazyPage(<AdminArea title={tenantName} timeZone={timeZone} />),
                  },
                ],
              },
            ],
          },
        ],
      },
    ],
    platform: [
      { path: "/login", element: lazyPage(<LoginPage />) },
      {
        element: <RequireAuth />,
        children: [
          { index: true, element: <Navigate to="/platform" replace /> },
          { path: "/platform/*", element: lazyPage(<PlatformArea />) },
        ],
      },
    ],
    signup: [
      { index: true, element: <Navigate to="/daftar" replace /> },
      { path: "/daftar", element: lazyPage(<SignupPage />) },
    ],
  }[bootstrap.kind];

  return [
    {
      path: "/",
      element: <Root />,
      children: [...byKind, { path: "*", element: <NotFoundPage /> }],
    },
  ];
}

export function createAppRouter(bootstrap: Bootstrap) {
  return createBrowserRouter(appRoutes(bootstrap));
}
