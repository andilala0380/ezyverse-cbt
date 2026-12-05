import { useMemo } from "react";
import { RouterProvider } from "react-router";

import { useBootstrap } from "@/app/bootstrap";
import { Loading } from "@/app/guards/Loading";
import { createAppRouter } from "@/app/router";
import { LoadFailedPage } from "@/areas/public/StatusPages";

export function App() {
  const { data, isError, refetch } = useBootstrap();
  const router = useMemo(() => (data ? createAppRouter(data) : null), [data]);
  if (router) return <RouterProvider router={router} />;
  if (isError) return <LoadFailedPage onRetry={() => void refetch()} />;
  return <Loading />;
}
