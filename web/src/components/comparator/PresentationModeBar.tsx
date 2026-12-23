interface PresentationModeBarProps {
  seed: string;
  canAddPreviousDay: boolean;
  presentationMode: boolean;
  onAddPreviousDay: () => void;
  onRandomizeSeed: () => void;
  onTogglePresentation: () => void;
  onShowAiSummary: () => void;
  onRunAiComparator: () => void;
}

export function PresentationModeBar({
  seed,
  canAddPreviousDay,
  presentationMode,
  onAddPreviousDay,
  onRandomizeSeed,
  onTogglePresentation,
  onShowAiSummary,
  onRunAiComparator,
}: PresentationModeBarProps) {
  return (
    <div className="action-row" role="toolbar" aria-label="Kontrol Comparator">
      <button
        type="button"
        className="btn-secondary"
        onClick={onAddPreviousDay}
        disabled={!canAddPreviousDay}
      >
        Tambah Hari Mundur
      </button>
      <button type="button" className="btn-secondary" onClick={onRandomizeSeed}>
        Acak Urutan (Seed: {seed})
      </button>
      <button
        type="button"
        aria-pressed={presentationMode}
        className={presentationMode ? "btn-primary" : "btn-secondary"}
        onClick={onTogglePresentation}
      >
        {presentationMode ? "Keluar Presentasi" : "Mode Presentasi"}
      </button>
      <button type="button" className="btn-secondary" onClick={onShowAiSummary}>
        Ringkasan AI
      </button>
      <button type="button" className="btn-secondary" onClick={onRunAiComparator}>
        Analisis AI Comparator
      </button>
      <a className="btn-secondary" href="/api/v1/comparator/export?format=xlsx">
        Ekspor Excel
      </a>
      <a className="btn-secondary" href="/api/v1/comparator/export?format=pdf">
        Ekspor PDF
      </a>
    </div>
  );
}
