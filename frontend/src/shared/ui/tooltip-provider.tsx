// `TooltipProvider` dipisah dari `tooltip.tsx` karena dipasang di shell (`app/providers.tsx`):
// shell hanya memuat penyedia, sedangkan popup tooltip beserta kode posisinya ikut chunk halaman
// yang memakainya (anggaran bundle FE §4).
import { Tooltip as TooltipPrimitive } from "@base-ui/react/tooltip";

export function TooltipProvider({ delay = 0, ...props }: TooltipPrimitive.Provider.Props) {
  return <TooltipPrimitive.Provider data-slot="tooltip-provider" delay={delay} {...props} />;
}
