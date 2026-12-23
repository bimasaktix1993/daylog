import { useMutation, useQuery } from "@tanstack/react-query";
import { useMemo, useState } from "react";
import { queryKeys } from "../api/queryClient";
import type { CellStatus } from "../components/comparator/ComparatorCell";

export interface MatrixRow {
  user_id: string;
  full_name: string;
  cells: Record<string, CellStatus>;
}

export interface TeamBranchActivity {
  id: string;
  title: string;
  date: string;
}

interface ComparatorPayload {
  dates: string[];
  rows: MatrixRow[];
  team_branch_activities: TeamBranchActivity[];
}

export interface AiComparatorResult {
  label: string;
  interpretation: string;
  carry_overs: string[];
  blockers: string[];
  recurring_tasks: string[];
  citations: Array<{ source_id: string; entry_date: string; owner_name: string }>;
}

export const MAX_COLUMNS = 8;
export const VIRTUAL_WINDOW_SIZE = 30;

function subtractDay(iso: string): string {
  const d = new Date(`${iso}T00:00:00Z`);
  d.setUTCDate(d.getUTCDate() - 1);
  return d.toISOString().slice(0, 10);
}

async function fetchComparatorMatrix(seed: string): Promise<ComparatorPayload | null> {
  const res = await fetch(`/api/v1/comparator?seed=${encodeURIComponent(seed)}`, {
    credentials: "include",
  });
  if (!res.ok) return null;
  return (await res.json()) as ComparatorPayload;
}

export function useComparatorMatrix(seed: string) {
  const [extraDaysState, setExtraDaysState] = useState<{ seed: string; count: number }>({
    seed,
    count: 0,
  });
  const [scrollState, setScrollState] = useState<{ seed: string; offset: number }>({
    seed,
    offset: 0,
  });

  const extraDays = extraDaysState.seed === seed ? extraDaysState.count : 0;
  const scrollOffset = scrollState.seed === seed ? scrollState.offset : 0;

  const matrixQuery = useQuery({
    queryKey: queryKeys.comparatorMatrix(seed),
    queryFn: () => fetchComparatorMatrix(seed),
  });

  const aiMutation = useMutation({
    mutationFn: async (range: { from: string; to: string }): Promise<AiComparatorResult | null> => {
      const res = await fetch("/api/v1/ai/comparator", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        credentials: "include",
        body: JSON.stringify(range),
      });
      if (!res.ok) return null;
      return (await res.json()) as AiComparatorResult;
    },
  });

  const baseDates = useMemo(
    () => (matrixQuery.data?.dates ?? []).slice(0, MAX_COLUMNS),
    [matrixQuery.data?.dates],
  );

  const dates = useMemo(() => {
    if (baseDates.length === 0 || extraDays <= 0) return baseDates;
    const expanded = [...baseDates];
    for (let i = 0; i < extraDays && expanded.length < MAX_COLUMNS; i += 1) {
      expanded.unshift(subtractDay(expanded[0]));
    }
    return expanded;
  }, [baseDates, extraDays]);

  const rows = matrixQuery.data?.rows ?? [];
  const teamActivities = matrixQuery.data?.team_branch_activities ?? [];

  function setScrollOffset(updater: number | ((prev: number) => number)) {
    setScrollState((prev) => {
      const current = prev.seed === seed ? prev.offset : 0;
      const next = typeof updater === "function" ? updater(current) : updater;
      return { seed, offset: next };
    });
  }

  function addPreviousDay() {
    if (dates.length >= MAX_COLUMNS || dates.length === 0) return;
    setExtraDaysState((prev) => ({
      seed,
      count: (prev.seed === seed ? prev.count : 0) + 1,
    }));
  }

  async function runAiComparator() {
    const sorted = [...dates].sort();
    const today = new Date().toISOString().slice(0, 10);
    await aiMutation.mutateAsync({
      from: sorted[0] ?? today,
      to: sorted[sorted.length - 1] ?? today,
    });
  }

  const isVirtualized = rows.length > VIRTUAL_WINDOW_SIZE;
  const visibleRows = isVirtualized
    ? rows.slice(scrollOffset, scrollOffset + VIRTUAL_WINDOW_SIZE)
    : rows;

  return {
    loading: matrixQuery.isLoading,
    dates,
    rows,
    visibleRows,
    teamActivities,
    isVirtualized,
    scrollOffset,
    setScrollOffset,
    addPreviousDay,
    aiComparator: aiMutation.data ?? null,
    runAiComparator,
  };
}
