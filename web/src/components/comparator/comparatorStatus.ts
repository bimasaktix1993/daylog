export type CellStatus =
  | "filled"
  | "missing"
  | "draft_private"
  | "on_leave"
  | "holiday"
  | "unscheduled"
  | "unknown"
  | "integration_only";

export interface ComparatorStatusMeta {
  icon: string;
  label: string;
  className: string;
  bgHex: string;
  fgHex: string;
  borderHex: string;
}

export const COMPARATOR_STATUS_META: Record<CellStatus, ComparatorStatusMeta> = {
  filled: {
    icon: "✓",
    label: "Terisi",
    className: "status-filled",
    bgHex: "#dcfce7",
    fgHex: "#14532d",
    borderHex: "#16a34a",
  },
  missing: {
    icon: "✗",
    label: "Belum Mengisi",
    className: "status-missing",
    bgHex: "#fee2e2",
    fgHex: "#7f1d1d",
    borderHex: "#dc2626",
  },
  draft_private: {
    icon: "✎",
    label: "Draft (Pribadi)",
    className: "status-draft",
    bgHex: "#fef3c7",
    fgHex: "#78350f",
    borderHex: "#d97706",
  },
  on_leave: {
    icon: "◔",
    label: "Cuti",
    className: "status-leave",
    bgHex: "#e0f2fe",
    fgHex: "#0c4a6e",
    borderHex: "#0284c7",
  },
  holiday: {
    icon: "★",
    label: "Libur",
    className: "status-holiday",
    bgHex: "#f3e8ff",
    fgHex: "#581c87",
    borderHex: "#9333ea",
  },
  unscheduled: {
    icon: "—",
    label: "Tidak Dijadwalkan",
    className: "status-off",
    bgHex: "#f1f5f9",
    fgHex: "#334155",
    borderHex: "#64748b",
  },
  unknown: {
    icon: "?",
    label: "Status Tidak Diketahui",
    className: "status-unknown",
    bgHex: "#e5e7eb",
    fgHex: "#1f2937",
    borderHex: "#4b5563",
  },
  integration_only: {
    icon: "⚡",
    label: "Hanya Aktivitas Integrasi",
    className: "status-integration",
    bgHex: "#e0e7ff",
    fgHex: "#312e81",
    borderHex: "#4f46e5",
  },
};
