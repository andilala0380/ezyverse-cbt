// Shell ringan halaman ujian (FE §4, §6): tanpa TailAdmin, tanpa efek blur/gradien.
import { Outlet } from "react-router";

export function ExamLayout({ title }: { title: string }) {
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
