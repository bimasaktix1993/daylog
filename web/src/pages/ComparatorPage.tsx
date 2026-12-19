import { useEffect, useState } from "react";
import { useSearchParams } from "react-router-dom";
import { EmptyState, LoadingState } from "../components/StateViews";

export type CellStatus =
  | "filled"
  | "missing"
  | "draft_private"
  | "on_leave"
  | "holiday"
  | "unscheduled"
  | "unknown"
  | "integration_only";

const STATUS_META: Record<CellStatus, { icon: string; label: string; className: string }> = {
  filled: { icon: "✓", label: "Terisi", className: "status-filled" },
  missing: { icon: "✗", label: "Belum Mengisi", className: "status-missing" },
  draft_private: { icon: "✎", label: "Draft (Pribadi)", className: "status-draft" },
  on_leave: { icon: "◔", label: "Cuti", className: "status-leave" },
  holiday: { icon: "★", label: "Libur", className: "status-holiday" },
  unscheduled: { icon: "—", label: "Tidak Dijadwalkan", className: "status-off" },
  unknown: { icon: "?", label: "Status Tidak Diketahui", className: "status-unknown" },
  integration_only: {
    icon: "⚡",
    label: "Hanya Aktivitas Integrasi",
    className: "status-integration",
  },
};

interface MatrixRow {
  user_id: string;
  full_name: string;
  cells: Record<string, CellStatus>;
}

interface TeamBranchActivity {
  id: string;
  title: string;
  date: string;
}

interface ComparatorPayload {
  dates: string[];
  rows: MatrixRow[];
  team_branch_activities: TeamBranchActivity[];
}

const MAX_COLUMNS = 8;
const VIRTUAL_WINDOW_SIZE = 30;

function subtractDay(iso: string): string {
  const d = new Date(`${iso}T00:00:00Z`);
  d.setUTCDate(d.getUTCDate() - 1);
  return d.toISOString().slice(0, 10);
}

export function ComparatorPage() {
  const [searchParams, setSearchParams] = useSearchParams();
  const seed = searchParams.get("seed") ?? "1";

  const [loading, setLoading] = useState(true);
  const [dates, setDates] = useState<string[]>([]);
  const [rows, setRows] = useState<MatrixRow[]>([]);
  const [teamActivities, setTeamActivities] = useState<TeamBranchActivity[]>([]);
  const [presentationMode, setPresentationMode] = useState(false);
  const [aiSummary, setAiSummary] = useState<string | null>(null);
  const [aiComparator, setAiComparator] = useState<{
    label: string;
    interpretation: string;
    carry_overs: string[];
    blockers: string[];
    recurring_tasks: string[];
    citations: Array<{ source_id: string; entry_date: string; owner_name: string }>;
  } | null>(null);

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
  const [scrollOffset, setScrollOffset] = useState(0);

  useEffect(() => {
    setLoading(true);
    fetch(`/api/v1/comparator?seed=${encodeURIComponent(seed)}`, { credentials: "include" })
      .then((r) => (r.ok ? r.json() : null))
      .then((data: ComparatorPayload | null) => {
        if (data) {
          setDates(data.dates.slice(0, MAX_COLUMNS));
          setRows(data.rows);
          setTeamActivities(data.team_branch_activities ?? []);
        }
      })
      .finally(() => setLoading(false));
  }, [seed]);

  function addPreviousDay() {
    if (dates.length >= MAX_COLUMNS || dates.length === 0) return;
    setDates((prev) => [subtractDay(prev[0]), ...prev]);
  }

  function randomizeSeed() {
    const nextSeed = String(Math.floor(Math.random() * 1_000_000));
    const next = new URLSearchParams(searchParams);
    next.set("seed", nextSeed);
    setSearchParams(next);
  }

  const isVirtualized = rows.length > VIRTUAL_WINDOW_SIZE;
  const visibleRows = isVirtualized
    ? rows.slice(scrollOffset, scrollOffset + VIRTUAL_WINDOW_SIZE)
    : rows;

  if (loading) {
    return (
      <section className="page-container">
        <h1>Tim &amp; Comparator</h1>
        <LoadingState message="Memuat matriks Comparator..." />
      </section>
    );
  }

  return (
    <section
      className="page-container"
      data-presentation={presentationMode ? "true" : "false"}
    >
      <h1>Tim &amp; Comparator</h1>

      <div className="action-row">
        <button
          type="button"
          className="btn-secondary"
          onClick={addPreviousDay}
          disabled={dates.length >= MAX_COLUMNS}
        >
          Tambah Hari Mundur
        </button>
        <button type="button" className="btn-secondary" onClick={randomizeSeed}>
          Acak Urutan (Seed: {seed})
        </button>
        <button
          type="button"
          className="btn-secondary"
          onClick={() => setPresentationMode((v) => !v)}
        >
          {presentationMode ? "Keluar Presentasi" : "Mode Presentasi"}
        </button>
        <button
          type="button"
          className="btn-secondary"
          onClick={() =>
            setAiSummary("Ringkasan tim siap ditampilkan dari API AI Gateway.")
          }
        >
          Ringkasan AI
        </button>
        <button type="button" className="btn-secondary" onClick={runAiComparator}>
          Analisis AI Comparator
        </button>
        <a className="btn-secondary" href="/api/v1/comparator/export?format=xlsx">
          Ekspor Excel
        </a>
        <a className="btn-secondary" href="/api/v1/comparator/export?format=pdf">
          Ekspor PDF
        </a>
      </div>

      {aiSummary && (
        <section className="ai-preview-box" aria-label="AI Summary Comparator">
          <span className="ai-badge">Dihasilkan AI</span>
          <p>{aiSummary}</p>
        </section>
      )}

      {aiComparator && (
        <section className="ai-preview-box" aria-label="Analisis AI Comparator">
          <span className="ai-badge">{aiComparator.label}</span>
          <p>{aiComparator.interpretation}</p>
          <h3>Carry-over (Tertunda)</h3>
          <ul>
            {aiComparator.carry_overs.map((item) => (
              <li key={item}>{item}</li>
            ))}
          </ul>
          <h3>Blocker</h3>
          <ul>
            {aiComparator.blockers.map((item) => (
              <li key={item}>{item}</li>
            ))}
          </ul>
          <h3>Tugas Berulang Tanpa Progres</h3>
          <ul>
            {aiComparator.recurring_tasks.map((item) => (
              <li key={item}>{item}</li>
            ))}
          </ul>
        </section>
      )}

      {visibleRows.length === 0 ? (
        <EmptyState
          title="Belum ada anggota tim"
          description="Tidak ada data anggota yang dapat ditampilkan sesuai hak akses Anda."
        />
      ) : (
        <div className="matrix-scroll">
          <table className="comparator-matrix" role="grid" aria-label="Matriks Comparator">
            <thead>
              <tr role="row">
                <th role="columnheader">Anggota</th>
                {dates.map((d) => (
                  <th key={d} role="columnheader">
                    {d}
                  </th>
                ))}
              </tr>
            </thead>
            <tbody>
              {visibleRows.map((row) => (
                <tr key={row.user_id} role="row">
                  <th scope="row" role="rowheader">
                    {row.full_name}
                  </th>
                  {dates.map((d) => {
                    const st = row.cells[d] ?? "unknown";
                    const meta = STATUS_META[st] ?? STATUS_META.unknown;
                    return (
                      <td
                        key={`${row.user_id}-${d}`}
                        role="gridcell"
                        tabIndex={0}
                        className={`matrix-cell ${meta.className}`}
                      >
                        <span aria-hidden="true">{meta.icon}</span> {meta.label}
                      </td>
                    );
                  })}
                </tr>
              ))}
              {teamActivities.length > 0 && (
                <tr role="row" className="team-branch-row">
                  <th scope="row" role="rowheader">
                    Team/Branch Activity
                  </th>
                  {dates.map((d) => {
                    const items = teamActivities.filter((a) => a.date === d);
                    return (
                      <td key={`tb-${d}`} role="gridcell" tabIndex={0} className="matrix-cell">
                        {items.length > 0 ? items.map((i) => i.title).join(", ") : "—"}
                      </td>
                    );
                  })}
                </tr>
              )}
            </tbody>
          </table>

          {isVirtualized && (
            <div className="action-row">
              <button
                type="button"
                className="btn-secondary"
                disabled={scrollOffset === 0}
                onClick={() => setScrollOffset((o) => Math.max(0, o - VIRTUAL_WINDOW_SIZE))}
              >
                Sebelumnya
              </button>
              <button
                type="button"
                className="btn-secondary"
                disabled={scrollOffset + VIRTUAL_WINDOW_SIZE >= rows.length}
                onClick={() => setScrollOffset((o) => o + VIRTUAL_WINDOW_SIZE)}
              >
                Berikutnya
              </button>
            </div>
          )}
        </div>
      )}
    </section>
  );
}
