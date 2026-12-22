import { useState } from "react";
import { useSearchParams } from "react-router-dom";
import { ComparatorCell, type CellStatus } from "../components/comparator/ComparatorCell";
import { PresentationModeBar } from "../components/comparator/PresentationModeBar";
import { EmptyState, LoadingState } from "../components/StateViews";
import {
  MAX_COLUMNS,
  useComparatorMatrix,
  VIRTUAL_WINDOW_SIZE,
} from "../hooks/useComparatorMatrix";

export type { CellStatus };

export function ComparatorPage() {
  const [searchParams, setSearchParams] = useSearchParams();
  const seed = searchParams.get("seed") ?? "1";
  const [presentationMode, setPresentationMode] = useState(false);
  const [aiSummary, setAiSummary] = useState<string | null>(null);

  const {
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
  } = useComparatorMatrix(seed);

  function randomizeSeed() {
    const nextSeed = String(Math.floor(Math.random() * 1_000_000));
    const next = new URLSearchParams(searchParams);
    next.set("seed", nextSeed);
    setSearchParams(next);
  }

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

      <PresentationModeBar
        seed={seed}
        canAddPreviousDay={dates.length < MAX_COLUMNS}
        presentationMode={presentationMode}
        onAddPreviousDay={addPreviousDay}
        onRandomizeSeed={randomizeSeed}
        onTogglePresentation={() => setPresentationMode((v) => !v)}
        onShowAiSummary={() =>
          setAiSummary("Ringkasan tim siap ditampilkan dari API AI Gateway.")
        }
        onRunAiComparator={runAiComparator}
      />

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
                  {dates.map((d) => (
                    <ComparatorCell key={`${row.user_id}-${d}`} status={row.cells[d] ?? "unknown"} />
                  ))}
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
