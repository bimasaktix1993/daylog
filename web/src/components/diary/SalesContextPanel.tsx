import type { SalesContextDto } from "../../api/diary";

interface SalesContextPanelProps {
  salesContext: SalesContextDto;
}

export function SalesContextPanel({ salesContext }: SalesContextPanelProps) {
  return (
    <section className="card" aria-label="Konteks Sales 7 Hari">
      <h2>Konteks Sales (Read-Only, 7 Hari)</h2>
      <p>Prospek baru: {salesContext.leads.length}</p>
      <p>Log aktivitas: {salesContext.activities.length}</p>
      <p>Rencana 7 hari ke depan: {salesContext.upcoming_plans.length}</p>
    </section>
  );
}
