// Bantuan uji halaman ujian: data router memori (form memakai `useBlocker`), QueryClient tanpa
// retry, dan i18n `id`.
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { render } from "@testing-library/react";
import type { ReactNode } from "react";
import { I18nextProvider } from "react-i18next";
import { createMemoryRouter, RouterProvider } from "react-router";

import { i18n } from "@/shared/i18n";

import type { Exam } from "../api";

export function renderRoutes(routes: { path: string; element: ReactNode }[], start: string) {
  const client = new QueryClient({
    defaultOptions: { queries: { retry: false }, mutations: { retry: false } },
  });
  const router = createMemoryRouter(routes, { initialEntries: [start] });
  const view = render(
    <QueryClientProvider client={client}>
      <I18nextProvider i18n={i18n}>
        <RouterProvider router={router} />
      </I18nextProvider>
    </QueryClientProvider>,
  );
  return { ...view, router, client };
}

export function sampleExam(over: Partial<Exam> = {}): Exam {
  return {
    id: "e1",
    title: "PTS Matematika",
    subject_id: "s1",
    exam_type_id: "t1",
    package_id: "p1",
    duration_minutes: 90,
    kkm: 75,
    shuffle_questions: false,
    shuffle_options: false,
    show_score: false,
    hide_token: false,
    token: "123456",
    question_count: 40,
    session_windows: [],
    class_ids: [],
    religion_filter: null,
    late_cut: false,
    created_by: "u1",
    created_at: "2026-12-24T00:00:00Z",
    updated_at: "2026-12-24T00:00:00Z",
    ...over,
  };
}
