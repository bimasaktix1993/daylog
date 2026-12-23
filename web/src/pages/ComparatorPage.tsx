import { useEffect, useRef, useState, type KeyboardEvent } from "react";
import { useSearchParams } from "react-router-dom";
import { EnsureQueryProvider } from "../api/QueryProvider";
import { ComparatorCell, type CellStatus } from "../components/comparator/ComparatorCell";
import { PresentationModeBar } from "../components/comparator/PresentationModeBar";
import { EmptyState, LoadingState } from "../components/StateViews";
import {
  MAX_COLUMNS,
  useComparatorMatrix,
  VIRTUAL_WINDOW_SIZE,
} from "../hooks/useComparatorMatrix";

export type { CellStatus };

function ComparatorPageContent() {
  const [searchParams, setSearchParams] = useSearchParams();
  const seed = searchParams.get("seed") ?? "1";
  const [presentationMode, setPresentationMode] = useState(false);
  const [aiSummary, setAiSummary] = useState<string | null>(null);
  const tableRef = useRef<HTMLTableElement | null>(null);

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

  useEffect(() => {
    if (!presentationMode) return;
    function onKeyDown(e: globalThis.KeyboardEvent) {
      if (e.key === "Escape") {
        setPresentationMode(false);
      }
    }
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [presentationMode]);

  function randomizeSeed() {
    const nextSeed = String(Math.floor(Math.random() * 1_000_000));
    const next = new URLSearchParams(searchParams);
    next.set("seed", nextSeed);
    setSearchParams(next);
  }

  const totalGridRows = visibleRows.length + (teamActivities.length > 0 ? 1 : 0);

  function handleCellKeyDown(event: KeyboardEvent<HTMLTableCellElement>) {
    const currentRow = Number(event.currentTarget.dataset.rowIndex);
    const currentCol = Number(event.currentTarget.dataset.colIndex);
    if (Number.isNaN(currentRow) || Number.isNaN(currentCol)) return;

    let nextRow = currentRow;
    let nextCol = currentCol;

    switch (event.key) {
      case "ArrowRight":
        nextCol = Math.min(dates.length - 1, currentCol + 1);
        break;
      case "ArrowLeft":
        nextCol = Math.max(0, currentCol - 1);
        break;
      case "ArrowDown":
        nextRow = Math.min(totalGridRows - 1, currentRow + 1);
        break;
      case "ArrowUp":
        nextRow = Math.max(0, currentRow - 1);
        break;
      case "Home":
        nextCol = 0;
        break;
      case "End":
        nextCol = Math.max(0, dates.length - 1);
        break;
      default:
        return;
    }

    if (nextRow === currentRow && nextCol === currentCol) return;
    event.preventDefault();
    const target = tableRef.current?.querySelector<HTMLTableCellElement>(
      `[role="gridcell"][data-row-index="${nextRow}"][data-col-index="${nextCol}"]`,
    );
    target?.focus();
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
      className={`page-container${presentationMode ? " presentation-mode" : ""}`}
      data-presentation={presentationMode ? "true" : "false"}
    >
      <div className="flex flex-wrap items-center justify-between gap-2">
        <h1>Tim &amp; Comparator</h1>
        {presentationMode && (
          <span className="rounded-full bg-daylog-primary px-3 py-1 text-xs font-semibold text-white">
            Mode Presentasi (Tekan Esc untuk keluar)
          </span>
        )}
      </div>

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
          <table
            ref={tableRef}
            className="comparator-matrix"
            role="grid"
            aria-label="Matriks Comparator"
          >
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
              {visibleRows.map((row, rowIndex) => (
                <tr key={row.user_id} role="row">
                  <th scope="row" role="rowheader">
                    {row.full_name}
                  </th>
                  {dates.map((d, colIndex) => (
                    <ComparatorCell
                      key={`${row.user_id}-${d}`}
                      status={row.cells[d] ?? "unknown"}
                      memberName={row.full_name}
                      date={d}
                      rowIndex={rowIndex}
                      colIndex={colIndex}
                      onNavigateKeyDown={handleCellKeyDown}
                    />
                  ))}
                </tr>
              ))}
              {teamActivities.length > 0 && (
                <tr role="row" className="team-branch-row">
                  <th scope="row" role="rowheader">
                    Team/Branch Activity
                  </th>
                  {dates.map((d, colIndex) => {
                    const items = teamActivities.filter((a) => a.date === d);
                    const text = items.length > 0 ? items.map((i) => i.title).join(", ") : "—";
                    return (
                      <td
                        key={`tb-${d}`}
                        role="gridcell"
                        tabIndex={0}
                        aria-label={`Team/Branch Activity, ${d}: ${text}`}
                        data-row-index={visibleRows.length}
                        data-col-index={colIndex}
                        onKeyDown={handleCellKeyDown}
                        className="matrix-cell"
                      >
                        {text}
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

export function ComparatorPage() {
  return (
    <EnsureQueryProvider>
      <ComparatorPageContent />
    </EnsureQueryProvider>
  );
}
