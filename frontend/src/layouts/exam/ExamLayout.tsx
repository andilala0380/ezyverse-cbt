// Shell ringan halaman ujian (FE §4, §6): tanpa TailAdmin, tanpa efek blur/gradien.
import { useEffect } from "react";
import { Outlet } from "react-router";

import { exitFullscreen } from "@/shared/lib/screen";

export function ExamLayout({ title }: { title: string }) {
  // Siswa keluar dari halaman pengerjaan, yang punya shell sendiri: layar penuh tidak lagi dibutuhkan.
  useEffect(() => void exitFullscreen(), []);
  return (
    <div className="flex min-h-svh flex-col bg-background">
      <header className="border-b border-border px-4 py-3">
        <span className="font-semibold">{title}</span>
      </header>
      <main className="mx-auto w-full max-w-5xl flex-1 p-4">
        <Outlet />
      </main>
    </div>
  );
}
