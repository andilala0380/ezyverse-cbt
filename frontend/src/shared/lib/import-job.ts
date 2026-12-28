// Import berkas lewat job latar (Q-115, Q-121, Q-143, Q-144): unggah multipart dengan
// `Idempotency-Key`, lalu `GET /jobs/{id}` dibaca tiap 2 detik sampai job berakhir. Keadaannya
// dipegang halaman, sehingga menutup dialog tidak menghentikan pemantauan.
import { useMutation, useQuery, useQueryClient, type QueryKey } from "@tanstack/react-query";
import { useEffect, useState } from "react";

import { api } from "@/shared/lib/api-client";
import type { components } from "@/shared/types/api";

export type Job = components["schemas"]["JobResponse"];
export type JobError = components["schemas"]["JobErrorResponse"];

/** Berkas pilihan dan kuncinya: mengirim ulang berkas yang sama tidak membuat import ganda. */
export type Upload = { file: File; key: string };

const POLL_MS = 2_000;

/** Bagian `init` openapi-fetch untuk satu berkas di field `file`. */
export function multipart({ file, key }: Upload) {
  return {
    params: { header: { "Idempotency-Key": key } },
    // Tipe OpenAPI berkas biner adalah string; isi sebenarnya disusun `bodySerializer`.
    body: { file: file.name },
    bodySerializer: () => {
      const form = new FormData();
      form.append("file", file);
      return form;
    },
  };
}

export const hasEnded = (job: Job | undefined) =>
  job?.status === "succeeded" || job?.status === "failed";

/** Memantau job sampai berakhir, lalu query `refresh` dimuat ulang. */
export function useJob(jobId: string | null, refresh: QueryKey) {
  const client = useQueryClient();
  const job = useQuery({
    queryKey: ["jobs", jobId],
    queryFn: async () => {
      const { data } = await api.GET("/api/v1/jobs/{id}", {
        params: { path: { id: jobId ?? "" } },
      });
      if (!data) throw new Error("respons kosong");
      return data;
    },
    enabled: jobId !== null,
    refetchInterval: (query) => (hasEnded(query.state.data) ? false : POLL_MS),
  });

  const ended = hasEnded(job.data);
  const refreshKey = JSON.stringify(refresh);
  useEffect(() => {
    if (ended) void client.invalidateQueries({ queryKey: JSON.parse(refreshKey) as QueryKey });
  }, [ended, jobId, client, refreshKey]);
  return { job: job.data, jobError: job.error, ended };
}

/** `send` mengembalikan `job_id`; query `refresh` dimuat ulang setelah job berakhir. */
export function useImportJob(send: (upload: Upload) => Promise<string>, refresh: QueryKey) {
  const [picked, setPicked] = useState<Upload | null>(null);
  const [jobId, setJobId] = useState<string | null>(null);
  const upload = useMutation({ mutationFn: send, onSuccess: setJobId });
  const { job, jobError, ended } = useJob(jobId, refresh);

  const { reset } = upload;
  return {
    file: picked?.file ?? null,
    /** Berkas baru = kunci baru. */
    pick: (file: File | null) => {
      reset();
      setPicked(file && { file, key: crypto.randomUUID() });
    },
    start: () => {
      if (picked) upload.mutate(picked);
    },
    uploading: upload.isPending,
    uploadError: upload.error,
    started: jobId !== null,
    ended,
    job,
    jobError,
    /** Kembali ke pemilihan berkas. */
    restart: () => {
      reset();
      setPicked(null);
      setJobId(null);
    },
  };
}

export type ImportJob = ReturnType<typeof useImportJob>;
