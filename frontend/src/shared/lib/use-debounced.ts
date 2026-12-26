import { useEffect, useState } from "react";

/** `value` setelah tidak berubah selama `ms`; dipakai pencarian yang dikirim ke server. */
export function useDebounced<T>(value: T, ms = 300): T {
  const [settled, setSettled] = useState(value);
  useEffect(() => {
    const timer = setTimeout(() => setSettled(value), ms);
    return () => clearTimeout(timer);
  }, [value, ms]);
  return settled;
}
