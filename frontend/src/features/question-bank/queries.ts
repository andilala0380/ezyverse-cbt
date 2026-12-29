// Kunci query dan mutasi bank soal (FE §7.3).
import { keepPreviousData, useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { useSession } from "@/shared/lib/session";
import { collectAll, MAX_LIMIT, type Page, type PageSize } from "@/shared/lib/cursor";
import { useLoadedMe } from "@/shared/lib/me";

import { packageAccess } from "./access";
import {
  copyPackage,
  createPackage,
  createPassage,
  createQuestion,
  deletePackage,
  deletePassage,
  deleteQuestion,
  getPackage,
  getQuestion,
  listExamTypes,
  listPackages,
  listPassages,
  listQuestions,
  listShareRecipients,
  listSubjects,
  type PackageShare,
  type PackageBody,
  type PassageBody,
  type QuestionBody,
  type QuestionPackage,
  renamePackage,
  setShares,
  updatePassage,
  updateQuestion,
} from "./api";

export const bankKeys = {
  packages: ["question-bank", "packages"] as const,
  package: (id: string) => ["question-bank", "package", id] as const,
  questions: (id: string) => ["question-bank", "questions", id] as const,
  question: (id: string, questionId: string) =>
    ["question-bank", "question", id, questionId] as const,
  passages: (id: string) => ["question-bank", "passages", id] as const,
  sharing: (id: string) => ["question-bank", "sharing", id] as const,
  options: (kind: string) => ["question-bank", "options", kind] as const,
};

type Paged = { pageSize: PageSize; cursor?: string };

/** Satu halaman, atau semua halaman digabung untuk mode *Semua*. */
async function pageOf<T, P extends Page<T>>(
  { pageSize, cursor }: Paged,
  fetchPage: (query: { cursor?: string; limit: number }) => Promise<P & Page<T>>,
): Promise<P> {
  if (pageSize !== "all") return fetchPage({ cursor, limit: pageSize });
  let first: P | undefined;
  const items = await collectAll<T>(async (next) => {
    const page = await fetchPage({ cursor: next, limit: MAX_LIMIT });
    first ??= page;
    return page;
  });
  return { ...(first as P), items, next_cursor: null };
}

export function usePackages({ q, ...paged }: Paged & { q: string }) {
  return useQuery({
    queryKey: [...bankKeys.packages, { q, ...paged }],
    queryFn: () => pageOf(paged, (query) => listPackages({ q: q || undefined, ...query })),
    placeholderData: keepPreviousData,
  });
}

export function usePackage(id: string) {
  return useQuery({ queryKey: bankKeys.package(id), queryFn: () => getPackage(id) });
}

/** Tindakan yang boleh ditawarkan kepada pengguna di `pkg`. */
export function usePackageAccess() {
  const userId = useLoadedMe()?.user.id;
  const permissions = useSession((state) => state.permissions);
  return (pkg: QuestionPackage) =>
    packageAccess(pkg, userId, (permission) => permissions?.has(permission) ?? false);
}

const OPTION_STALE = 60_000;

export function usePackageOptions() {
  const subjects = useQuery({
    queryKey: bankKeys.options("subjects"),
    queryFn: listSubjects,
    staleTime: OPTION_STALE,
  });
  const examTypes = useQuery({
    queryKey: bankKeys.options("exam_types"),
    queryFn: listExamTypes,
    staleTime: OPTION_STALE,
  });
  return { subjects, examTypes };
}

/** Mutasi yang memuat ulang `keys` setelah berhasil. */
function useBankMutation<V, R>(
  mutationFn: (value: V) => Promise<R>,
  keys: readonly (readonly unknown[])[],
) {
  const client = useQueryClient();
  return useMutation({
    mutationFn,
    onSuccess: () => {
      for (const queryKey of keys) void client.invalidateQueries({ queryKey });
    },
  });
}

export const useCreatePackage = () =>
  useBankMutation((body: PackageBody) => createPackage(body), [bankKeys.packages]);

export const useRenamePackage = (id: string) =>
  useBankMutation(
    (name: string) => renamePackage(id, name),
    [bankKeys.packages, bankKeys.package(id)],
  );

export const useDeletePackage = () => useBankMutation(deletePackage, [bankKeys.packages]);

export const useCopyPackage = () => useBankMutation(copyPackage, [bankKeys.packages]);

/**
 * Daftar berbagi dan guru yang dapat dipilih (ADR-0020). Selalu dimuat baru saat dialog dibuka,
 * karena menyimpan mengganti seluruh daftar.
 */
export function useSharing(id: string) {
  return useQuery({
    queryKey: bankKeys.sharing(id),
    queryFn: async () => {
      const [pkg, recipients] = await Promise.all([
        getPackage(id),
        collectAll((cursor) => listShareRecipients(id, { cursor, limit: MAX_LIMIT })),
      ]);
      return { shares: pkg.shares, recipients };
    },
    staleTime: Infinity,
    gcTime: 0,
  });
}

export const useSetShares = (id: string) =>
  useBankMutation(
    (shares: PackageShare[]) => setShares(id, shares),
    [bankKeys.packages, bankKeys.package(id)],
  );

export type QuestionFilter = { type?: string; missingKey: boolean };

export function useQuestions(id: string, { type, missingKey, ...paged }: Paged & QuestionFilter) {
  return useQuery({
    queryKey: [...bankKeys.questions(id), { type, missingKey, ...paged }],
    queryFn: () =>
      pageOf(paged, (query) =>
        listQuestions(id, { type, missing_key: missingKey ? "true" : undefined, ...query }),
      ),
    placeholderData: keepPreviousData,
  });
}

/** Soal untuk editor: selalu dimuat baru saat dibuka, dan tidak berganti selama disunting. */
export function useQuestion(id: string, questionId: string) {
  return useQuery({
    queryKey: bankKeys.question(id, questionId),
    queryFn: () => getQuestion(id, questionId),
    staleTime: Infinity,
    gcTime: 0,
  });
}

/** `questionId` kosong = membuat soal baru. */
export const useSaveQuestion = (id: string, questionId: string | undefined) =>
  useBankMutation(
    (body: QuestionBody) =>
      questionId ? updateQuestion(id, questionId, body) : createQuestion(id, body),
    [bankKeys.questions(id)],
  );

export const useDeleteQuestion = (id: string) =>
  useBankMutation((questionId: string) => deleteQuestion(id, questionId), [bankKeys.questions(id)]);

/** Semua wacana paket. */
export function usePassages(id: string) {
  return useQuery({
    queryKey: bankKeys.passages(id),
    queryFn: () => collectAll((cursor) => listPassages(id, { cursor, limit: MAX_LIMIT })),
  });
}

/** `passageId` kosong = membuat wacana baru. */
export const useSavePassage = (id: string, passageId: string | undefined) =>
  useBankMutation(
    (body: PassageBody) => (passageId ? updatePassage(passageId, body) : createPassage(id, body)),
    [bankKeys.passages(id)],
  );

export const useDeletePassage = (id: string) =>
  useBankMutation(deletePassage, [bankKeys.passages(id)]);
