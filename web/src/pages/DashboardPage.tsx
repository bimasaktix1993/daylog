import { useEffect, useState } from "react";
import { LoadingState } from "../components/StateViews";

interface ComplianceData {
  required_workdays: number;
  compliant_days: number;
  compliance_rate_percent: number | null;
}

export function DashboardPage() {
  const [loading, setLoading] = useState(true);
  const [compliance, setCompliance] = useState<ComplianceData | null>(null);

  useEffect(() => {
    fetch("/api/v1/dashboard/member", { credentials: "include" })
      .then((r) => (r.ok ? r.json() : null))
      .then((d: { compliance?: ComplianceData } | null) => {
        if (d?.compliance) setCompliance(d.compliance);
      })
      .finally(() => setLoading(false));
  }, []);

  if (loading) {
    return (
      <section className="page-container">
        <h1>Dashboard</h1>
        <LoadingState message="Memuat ringkasan kepatuhan..." />
      </section>
    );
  }

  return (
    <section className="page-container">
      <h1>Dashboard</h1>
      <section className="card" aria-label="Ringkasan Kepatuhan">
        <h2>Tingkat Kepatuhan (Adil Cuti &amp; Libur)</h2>
        <p>
          <strong>
            {compliance?.compliance_rate_percent != null
              ? `${compliance.compliance_rate_percent}%`
              : "Tidak ada hari wajib"}
          </strong>
        </p>
        <p>
          {compliance?.compliant_days ?? 0} dari {compliance?.required_workdays ?? 0} hari kerja
          wajib telah dipublikasikan.
        </p>
      </section>
    </section>
  );
}
