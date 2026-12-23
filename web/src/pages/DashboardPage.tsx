import { useQuery } from "@tanstack/react-query";
import { queryKeys } from "../api/queryClient";
import { EnsureQueryProvider } from "../api/QueryProvider";
import { LoadingState } from "../components/StateViews";

interface ComplianceData {
  required_workdays: number;
  compliant_days: number;
  compliance_rate_percent: number | null;
}

async function fetchMemberCompliance(): Promise<ComplianceData | null> {
  const res = await fetch("/api/v1/dashboard/member", { credentials: "include" });
  if (!res.ok) return null;
  const data = (await res.json()) as { compliance?: ComplianceData } | null;
  return data?.compliance ?? null;
}

function DashboardPageContent() {
  const { isLoading, data: compliance } = useQuery({
    queryKey: queryKeys.dashboardMember(),
    queryFn: fetchMemberCompliance,
  });

  if (isLoading) {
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
      <section className="card space-y-2" aria-label="Ringkasan Kepatuhan">
        <h2>Tingkat Kepatuhan (Adil Cuti &amp; Libur)</h2>
        <p className="text-2xl font-bold text-daylog-primary">
          <strong>
            {compliance?.compliance_rate_percent != null
              ? `${compliance.compliance_rate_percent}%`
              : "Tidak ada hari wajib"}
          </strong>
        </p>
        <p className="text-sm text-slate-600">
          {compliance?.compliant_days ?? 0} dari {compliance?.required_workdays ?? 0} hari kerja
          wajib telah dipublikasikan.
        </p>
      </section>
    </section>
  );
}

export function DashboardPage() {
  return (
    <EnsureQueryProvider>
      <DashboardPageContent />
    </EnsureQueryProvider>
  );
}
