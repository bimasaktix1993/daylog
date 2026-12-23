import type { SalesContextDto } from "../../api/diary";

interface SalesContextPanelProps {
  salesContext: SalesContextDto;
}

export function SalesContextPanel({ salesContext }: SalesContextPanelProps) {
  return (
    <section
      className="card space-y-3 border-l-4 border-daylog-primary"
      aria-label="Konteks Sales 7 Hari"
    >
      <div className="flex items-center justify-between gap-2">
        <h2 className="text-base font-semibold text-slate-900">
          Konteks Sales (Read-Only, 7 Hari)
        </h2>
        <span className="rounded-full bg-slate-100 px-2.5 py-0.5 text-xs font-medium text-slate-700">
          Read-Only
        </span>
      </div>
      <div className="grid grid-cols-1 gap-2 sm:grid-cols-3 lg:grid-cols-1">
        <p className="m-0 rounded-lg border border-slate-200 bg-slate-50 px-3 py-2 text-sm text-slate-800">
          Prospek baru: <strong>{salesContext.leads.length}</strong>
        </p>
        <p className="m-0 rounded-lg border border-slate-200 bg-slate-50 px-3 py-2 text-sm text-slate-800">
          Log aktivitas: <strong>{salesContext.activities.length}</strong>
        </p>
        <p className="m-0 rounded-lg border border-slate-200 bg-slate-50 px-3 py-2 text-sm text-slate-800">
          Rencana 7 hari ke depan: <strong>{salesContext.upcoming_plans.length}</strong>
        </p>
      </div>
    </section>
  );
}
