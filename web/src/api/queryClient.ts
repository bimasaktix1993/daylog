import { QueryClient } from "@tanstack/react-query";

export const queryKeys = {
  diaryActivities: (entryDate: string) => ["diary", "activities", entryDate] as const,
  salesContext: (employeeCode: string) => ["diary", "sales-context", employeeCode] as const,
  comparatorMatrix: (seed: string) => ["comparator", "matrix", seed] as const,
  dashboardMember: () => ["dashboard", "member"] as const,
  search: (params: { query: string; from: string; to: string; semantic: boolean }) =>
    ["search", params.semantic ? "semantic" : "keyword", params.query, params.from, params.to] as const,
  adminSettings: () => ["admin", "settings"] as const,
};

export function createDaylogQueryClient() {
  return new QueryClient({
    defaultOptions: {
      queries: {
        staleTime: 30_000,
        gcTime: 5 * 60_000,
        retry: false,
        refetchOnWindowFocus: false,
      },
      mutations: {
        retry: false,
      },
    },
  });
}
