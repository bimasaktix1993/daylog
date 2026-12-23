import type { KeyboardEvent } from "react";
import { COMPARATOR_STATUS_META, type CellStatus } from "./comparatorStatus";

export type { CellStatus };

interface ComparatorCellProps {
  status: CellStatus;
  memberName?: string;
  date?: string;
  rowIndex?: number;
  colIndex?: number;
  onNavigateKeyDown?: (event: KeyboardEvent<HTMLTableCellElement>) => void;
}

export function ComparatorCell({
  status,
  memberName,
  date,
  rowIndex,
  colIndex,
  onNavigateKeyDown,
}: ComparatorCellProps) {
  const meta = COMPARATOR_STATUS_META[status] ?? COMPARATOR_STATUS_META.unknown;
  const ariaLabel =
    memberName && date ? `${memberName}, ${date}: ${meta.label}` : meta.label;

  return (
    <td
      role="gridcell"
      tabIndex={0}
      aria-label={ariaLabel}
      data-status={status}
      data-row-index={rowIndex}
      data-col-index={colIndex}
      onKeyDown={onNavigateKeyDown}
      className={`matrix-cell ${meta.className}`}
    >
      <span className="inline-flex items-center gap-1.5">
        <span aria-hidden="true" className="font-bold">
          {meta.icon}
        </span>
        <span>{meta.label}</span>
      </span>
    </td>
  );
}
