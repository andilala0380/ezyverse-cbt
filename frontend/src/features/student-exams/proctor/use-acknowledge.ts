// Konfirmasi *Saya Mengerti* (PRD STU-11; FE §11.3; ADR-0028): dicatat di perangkat, lalu dikirim sampai
// server menjawab. Saat offline kirimannya menunggu koneksi.
import { useMutation } from "@tanstack/react-query";
import { useState } from "react";

import { ApiError } from "@/shared/lib/api-client";
import { dropWarningAck, type LocalAck } from "@/shared/lib/offline";

import { acknowledgeWarning } from "../api";
import { RETRY_MS, SignedOut } from "../work/answer-saver";
import { ownRequests } from "../work/own-requests";

const signedOut = (error: Error) =>
  error instanceof SignedOut || (error instanceof ApiError && error.status === 401);

export function useAcknowledgeWarning(): (ack: LocalAck) => void {
  const [own] = useState(ownRequests);
  const { mutate } = useMutation({
    mutationFn: ({ examId, id }: LocalAck) => own(() => acknowledgeWarning(examId, id)),
    retry: (_, error) =>
      !signedOut(error) &&
      (!(error instanceof ApiError) || error.status === 429 || error.status >= 500),
    retryDelay: RETRY_MS,
    onSettled: async (_, error, { id }) => {
      // Sesi berakhir: catatannya tetap di perangkat dan dikirim saat siswa ini masuk lagi.
      if (!error || !signedOut(error)) await dropWarningAck(id);
    },
  });
  return mutate;
}
