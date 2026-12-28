// Toolbar di atas `Toolbar` Base UI: satu perhentian Tab, lalu tombol panah berpindah antar-tombol.
// Nama tombol dibaca pembaca layar dan tampil sebagai tooltip.
import { Toolbar as ToolbarPrimitive } from "@base-ui/react/toolbar";

import { cn } from "@/shared/lib/cn";
import { Button } from "@/shared/ui/button";
import { Tooltip, TooltipContent, TooltipTrigger } from "@/shared/ui/tooltip";

export function Toolbar({ className, ...props }: ToolbarPrimitive.Root.Props) {
  return (
    <ToolbarPrimitive.Root
      data-slot="toolbar"
      className={cn("flex flex-wrap items-center gap-0.5", className)}
      {...props}
    />
  );
}

export function ToolbarButton({
  label,
  ...props
}: ToolbarPrimitive.Button.Props & { label: string }) {
  return (
    <Tooltip>
      <TooltipTrigger
        render={
          <ToolbarPrimitive.Button
            render={<Button variant="ghost" size="icon" />}
            aria-label={label}
            {...props}
          />
        }
      />
      <TooltipContent>{label}</TooltipContent>
    </Tooltip>
  );
}

export function ToolbarSeparator({ className, ...props }: ToolbarPrimitive.Separator.Props) {
  return (
    <ToolbarPrimitive.Separator
      data-slot="toolbar-separator"
      className={cn("mx-1 h-5 w-px bg-border", className)}
      {...props}
    />
  );
}
