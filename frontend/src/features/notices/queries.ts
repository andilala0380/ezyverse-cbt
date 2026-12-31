// Data lonceng (PRD NTF-05, ADR-0032): dimuat lewat REST, dan dimuat ulang sesudah event yang tercatat
// di sana. Event-nya sendiri tidak membawa ID notifikasi.
import {
  useInfiniteQuery,
  useMutation,
  useQueryClient,
  type InfiniteData,
} from "@tanstack/react-query";
import { useMemo } from "react";

import { coalesced } from "@/shared/lib/coalesced";
import { useServerEvents, type ServerEvent } from "@/shared/lib/realtime";
import { RELOAD_MS } from "@/shared/lib/topic-sync";

import { listNotifications, markNotificationsRead, type NotificationPage } from "./api";
import { readEvent } from "./notices";

const KEY = ["notifications"];
type Bell = InfiniteData<NotificationPage, string | null>;

/** Kejadian yang disimpan di lonceng; `decided` dan jenis lain tidak (ADR-0032). */
function isRecorded(event: ServerEvent): boolean {
  const incoming = readEvent(event, 0);
  return incoming !== null && incoming.type !== "decided";
}

export function useNotifications() {
  const client = useQueryClient();
  const query = useInfiniteQuery({
    queryKey: KEY,
    queryFn: ({ pageParam }) => listNotifications(pageParam),
    initialPageParam: null as string | null,
    getNextPageParam: (page) => page.next_cursor ?? undefined,
  });
  // Pelanggaran beruntun di banyak layar staf tidak boleh membanjiri server.
  const reload = useMemo(
    () => coalesced(() => client.invalidateQueries({ queryKey: KEY }), RELOAD_MS),
    [client],
  );
  useServerEvents(
    (event) => {
      if (isRecorded(event)) reload();
    },
    (reconnected) => {
      if (reconnected) reload();
    },
  );
  const read = useMutation({
    mutationFn: markNotificationsRead,
    onSuccess: () => {
      client.setQueryData<Bell>(KEY, (bell) => {
        const [first, ...rest] = bell?.pages ?? [];
        return bell && first ? { ...bell, pages: [{ ...first, unread: 0 }, ...rest] } : bell;
      });
      // Kejadian yang masuk selagi menandai tetap terhitung.
      reload();
    },
  });
  return { ...query, reload, markRead: read.mutate };
}
