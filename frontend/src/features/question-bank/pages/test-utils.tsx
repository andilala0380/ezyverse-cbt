// Bantuan uji halaman bank soal: router memori (editor memakai `useBlocker`), `me`, dan izin.
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { act, render } from "@testing-library/react";
import { I18nextProvider } from "react-i18next";
import { createMemoryRouter, RouterProvider } from "react-router";

import { i18n } from "@/shared/i18n";
import { ME_KEY } from "@/shared/lib/me";
import { useSession } from "@/shared/lib/session";
import { TooltipProvider } from "@/shared/ui/tooltip-provider";

import type { Question, QuestionPackage } from "../api";
import PackagePage from "./PackagePage";
import PackagesPage from "./PackagesPage";
import QuestionPage from "./QuestionPage";

export const ALL_PERMISSIONS = [
  "questions:view",
  "questions:create",
  "questions:update",
  "questions:delete",
];

export function renderBank(start: string, permissions = ALL_PERMISSIONS, userId = "guru") {
  act(() => useSession.getState().setPermissions(permissions));
  const client = new QueryClient({
    defaultOptions: { queries: { retry: false }, mutations: { retry: false } },
  });
  client.setQueryData(ME_KEY, { user: { id: userId } });
  const router = createMemoryRouter(
    [
      { path: "/admin/question-packages", element: <PackagesPage /> },
      { path: "/admin/question-packages/:id", element: <PackagePage /> },
      { path: "/admin/question-packages/:id/questions/new", element: <QuestionPage /> },
      { path: "/admin/question-packages/:id/questions/:questionId", element: <QuestionPage /> },
    ],
    { initialEntries: [start] },
  );
  render(
    <QueryClientProvider client={client}>
      <I18nextProvider i18n={i18n}>
        <TooltipProvider>
          <RouterProvider router={router} />
        </TooltipProvider>
      </I18nextProvider>
    </QueryClientProvider>,
  );
  return router;
}

export const samplePackage = (over: Partial<QuestionPackage> = {}): QuestionPackage => ({
  id: "p1",
  code: "BING-X-PSAT-001",
  name: "PSAT Bahasa Inggris",
  subject_id: "s1",
  exam_type_id: "t1",
  grade_level: 10,
  owner_id: "guru",
  owner_name: "Bu Guru",
  owner_username: "guru1",
  locked: false,
  shares: [],
  created_at: "2026-12-28T00:00:00Z",
  updated_at: "2026-12-28T00:00:00Z",
  ...over,
});

export const sampleQuestion = (over: Partial<Question> = {}): Question => ({
  id: "q1",
  package_id: "p1",
  number: 1,
  type: "multiple_choice",
  content: "Ibu kota Indonesia?",
  explanation: null,
  weight: 1,
  passage_id: null,
  options: [
    { id: "o1", content: "Jakarta", is_correct: true },
    { id: "o2", content: "Bandung", is_correct: false },
  ],
  statements: [],
  pairs: [],
  media: {},
  missing_key: false,
  created_at: "2026-12-28T00:00:00Z",
  updated_at: "2026-12-28T00:00:00Z",
  ...over,
});

export const questionPage = (items: Question[], missing = 0) => ({
  items,
  next_cursor: null,
  summary: {
    total: items.length,
    missing_key: missing,
    by_type: {
      multiple_choice: items.length,
      complex_multiple_choice: 0,
      true_false: 0,
      multiple_true_false: 0,
      matching: 0,
      essay: 0,
    },
  },
});
