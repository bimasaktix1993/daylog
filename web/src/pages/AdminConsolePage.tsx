import { useQuery, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { queryKeys } from "../api/queryClient";
import { EnsureQueryProvider } from "../api/QueryProvider";
import { IdentityMigrationWizard } from "../components/IdentityMigrationWizard";
import { StandaloneModePanel } from "../components/StandaloneModePanel";

const TABS = [
  "Pengaturan Organisasi",
  "Mode Standalone (Mode 3)",
  "Migrasi Mode Identitas",
  "Tim & Role",
  "Integrasi & Replay Queue",
  "Kuota AI",
  "Audit Log (6 Kategori)",
] as const;

interface AdminSettingsSummary {
  org_name?: string;
  identity_mode?: string;
}

async function fetchAdminSettings(): Promise<AdminSettingsSummary | null> {
  const res = await fetch("/api/v1/admin/settings", { credentials: "include" });
  if (!res.ok) return null;
  return (await res.json()) as AdminSettingsSummary;
}

function AdminConsolePageContent() {
  const [activeTab, setActiveTab] = useState<(typeof TABS)[number]>(TABS[0]);
  const queryClient = useQueryClient();

  const settingsQuery = useQuery({
    queryKey: queryKeys.adminSettings(),
    queryFn: fetchAdminSettings,
    enabled: false,
  });

  function handleRefreshAdminCache() {
    void queryClient.invalidateQueries({ queryKey: ["admin"] });
    void settingsQuery.refetch();
  }

  return (
    <section className="page-container">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <h1>Admin Console</h1>
        <button
          type="button"
          className="btn-secondary text-xs"
          onClick={handleRefreshAdminCache}
          disabled={settingsQuery.isFetching}
        >
          {settingsQuery.isFetching ? "Menyegarkan..." : "Segarkan Cache Admin"}
        </button>
      </div>

      <div role="tablist" aria-label="Menu Admin Console" className="action-row">
        {TABS.map((tab) => (
          <button
            key={tab}
            type="button"
            role="tab"
            aria-selected={activeTab === tab}
            className={activeTab === tab ? "btn-primary" : "btn-secondary"}
            onClick={() => setActiveTab(tab)}
          >
            {tab}
          </button>
        ))}
      </div>

      <section className="card space-y-3" role="tabpanel" aria-label={activeTab}>
        <h2>{activeTab}</h2>
        {activeTab === "Mode Standalone (Mode 3)" ? (
          <StandaloneModePanel />
        ) : activeTab === "Migrasi Mode Identitas" ? (
          <IdentityMigrationWizard />
        ) : (
          <p className="text-sm text-slate-700">
            Kelola konfigurasi {activeTab.toLowerCase()} secara teraudit melalui API Admin.
          </p>
        )}
      </section>
    </section>
  );
}

export function AdminConsolePage() {
  return (
    <EnsureQueryProvider>
      <AdminConsolePageContent />
    </EnsureQueryProvider>
  );
}
