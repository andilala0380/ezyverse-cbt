// Dari registry shadcn/ui, style base-nova (MIT, lihat LICENSE-shadcn.md). Ikon diganti ikon TailAdmin.
import { cn } from "@/shared/lib/cn";

function Skeleton({ className, ...props }: React.ComponentProps<"div">) {
  return (
    <div
      data-slot="skeleton"
      className={cn("animate-pulse rounded-md bg-muted", className)}
      {...props}
    />
  );
}

export { Skeleton };
