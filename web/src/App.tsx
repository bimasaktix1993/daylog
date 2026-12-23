import { Navigate, Route, Routes } from "react-router-dom";
import { DaylogQueryProvider } from "./api/QueryProvider";
import { AppShell } from "./components/AppShell";
import { RoleGuard } from "./components/RoleGuard";
import { AdminConsolePage } from "./pages/AdminConsolePage";
import { ComparatorPage } from "./pages/ComparatorPage";
import { DashboardPage } from "./pages/DashboardPage";
import { LoginPage } from "./pages/LoginPage";
import { NotificationsPage } from "./pages/NotificationsPage";
import { OnboardingPage } from "./pages/OnboardingPage";
import { SearchHistoryPage } from "./pages/SearchHistoryPage";
import { TodayDiaryPage } from "./pages/TodayDiaryPage";

export default function App() {
  return (
    <DaylogQueryProvider>
      <Routes>
        <Route path="/login" element={<LoginPage />} />
        <Route
          path="/onboarding"
          element={
            <RoleGuard>
              <OnboardingPage />
            </RoleGuard>
          }
        />

        <Route
          element={
            <RoleGuard>
              <AppShell />
            </RoleGuard>
          }
        >
          <Route path="/today" element={<TodayDiaryPage />} />
          <Route path="/history" element={<SearchHistoryPage mode="history" />} />
          <Route path="/comparator" element={<ComparatorPage />} />
          <Route path="/search" element={<SearchHistoryPage mode="search" />} />
          <Route path="/dashboard" element={<DashboardPage />} />
          <Route path="/notifications" element={<NotificationsPage />} />

          <Route
            path="/admin/*"
            element={
              <RoleGuard allowedRoles={["admin"]}>
                <AdminConsolePage />
              </RoleGuard>
            }
          />
        </Route>

        <Route path="/" element={<Navigate to="/today" replace />} />
        <Route path="*" element={<Navigate to="/today" replace />} />
      </Routes>
    </DaylogQueryProvider>
  );
}
