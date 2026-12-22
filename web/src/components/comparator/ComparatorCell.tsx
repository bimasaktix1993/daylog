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

interface ComparatorCellProps {
  status: CellStatus;
}

export function ComparatorCell({ status }: ComparatorCellProps) {
  const meta = STATUS_META[status] ?? STATUS_META.unknown;
  return (
    <td role="gridcell" tabIndex={0} className={`matrix-cell ${meta.className}`}>
      <span aria-hidden="true">{meta.icon}</span> {meta.label}
    </td>
  );
}
