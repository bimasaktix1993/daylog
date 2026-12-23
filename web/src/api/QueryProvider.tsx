import { QueryClientContext, QueryClientProvider } from "@tanstack/react-query";
import { useContext, useState, type ReactNode } from "react";
import { createDaylogQueryClient } from "./queryClient";

export function DaylogQueryProvider({ children }: { children: ReactNode }) {
  const [client] = useState(() => createDaylogQueryClient());
  return <QueryClientProvider client={client}>{children}</QueryClientProvider>;
}

/**
 * Ensures a TanStack QueryClientProvider exists even when a page component
 * is rendered standalone in unit tests outside `<App />`.
 */
export function EnsureQueryProvider({ children }: { children: ReactNode }) {
  const existing = useContext(QueryClientContext);
  if (existing) {
    return <>{children}</>;
  }
  return <DaylogQueryProvider>{children}</DaylogQueryProvider>;
}
