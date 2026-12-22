import { useEffect, useState } from "react";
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

export function useComparatorMatrix(seed: string) {
  const [loadedSeed, setLoadedSeed] = useState<string | null>(null);
  const loading = loadedSeed !== seed;
  const [dates, setDates] = useState<string[]>([]);
  const [rows, setRows] = useState<MatrixRow[]>([]);
  const [teamActivities, setTeamActivities] = useState<TeamBranchActivity[]>([]);
  const [scrollOffset, setScrollOffset] = useState(0);
  const [aiComparator, setAiComparator] = useState<AiComparatorResult | null>(null);

  useEffect(() => {
    let cancelled = false;
    fetch(`/api/v1/comparator?seed=${encodeURIComponent(seed)}`, { credentials: "include" })
      .then((r) => (r.ok ? r.json() : null))
      .then((data: ComparatorPayload | null) => {
        if (!cancelled && data) {
          setDates(data.dates.slice(0, MAX_COLUMNS));
          setRows(data.rows);
          setTeamActivities(data.team_branch_activities ?? []);
        }
      })
      .finally(() => {
        if (!cancelled) {
          setLoadedSeed(seed);
        }
      });
    return () => {
      cancelled = true;
    };
  }, [seed]);

  function addPreviousDay() {
    if (dates.length >= MAX_COLUMNS || dates.length === 0) return;
    setDates((prev) => [subtractDay(prev[0]), ...prev]);
  }

  async function runAiComparator() {
    const sorted = [...dates].sort();
    const today = new Date().toISOString().slice(0, 10);
    const res = await fetch("/api/v1/ai/comparator", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      credentials: "include",
      body: JSON.stringify({
        from: sorted[0] ?? today,
        to: sorted[sorted.length - 1] ?? today,
      }),
    });
    if (res.ok) {
      setAiComparator(await res.json());
    }
  }

  const isVirtualized = rows.length > VIRTUAL_WINDOW_SIZE;
  const visibleRows = isVirtualized
    ? rows.slice(scrollOffset, scrollOffset + VIRTUAL_WINDOW_SIZE)
    : rows;

  return {
    loading,
    dates,
    rows,
    visibleRows,
    teamActivities,
    isVirtualized,
    scrollOffset,
    setScrollOffset,
    addPreviousDay,
    aiComparator,
    runAiComparator,
  };
}
