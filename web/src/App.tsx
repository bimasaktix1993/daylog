import { Navigate, Route, Routes } from "react-router-dom";
import { AppShell } from "./components/AppShell";
import { RoleGuard } from "./components/RoleGuard";
import { EmptyState } from "./components/StateViews";
import { LoginPage } from "./pages/LoginPage";
import { OnboardingPage } from "./pages/OnboardingPage";

function PlaceholderPage({ title, description }: { title: string; description: string }) {
  return (
    <section className="page-container">
      <h1>{title}</h1>
      <EmptyState title="Belum ada konten" description={description} />
    </section>
  );
}

export default function App() {
  return (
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
        <Route
          path="/today"
          element={
            <PlaceholderPage
              title="Daylog Hari Ini"
              description="Tulis catatan kerja harian Anda di sini."
            />
          }
        />
        <Route
          path="/history"
          element={
            <PlaceholderPage
              title="Riwayat Saya"
              description="Daftar harian, mingguan, dan status kepatuhan pribadi Anda."
            />
          }
        />
        <Route
          path="/comparator"
          element={
            <PlaceholderPage
              title="Tim & Comparator"
              description="Matriks briefing harian tim Anda."
            />
          }
        />
        <Route
          path="/search"
          element={
            <PlaceholderPage
              title="Pencarian"
              description="Cari catatan kerja sesuai hak akses Anda."
            />
          }
        />
        <Route
          path="/dashboard"
          element={
            <PlaceholderPage
              title="Dashboard"
              description="Ringkasan kepatuhan dan kendala sesuai peran Anda."
            />
          }
        />
        <Route
          path="/notifications"
          element={
            <PlaceholderPage
              title="Notifikasi & Pengaturan"
              description="Kelola kotak notifikasi, preferensi pengingat, dan keamanan akun."
            />
          }
        />

        <Route
          path="/admin/*"
          element={
            <RoleGuard allowedRoles={["admin"]}>
              <PlaceholderPage
                title="Administrator"
                description="Panel pengaturan organisasi, integrasi, keamanan, dan audit log."
              />
            </RoleGuard>
          }
        />
      </Route>

      <Route path="/" element={<Navigate to="/today" replace />} />
      <Route path="*" element={<Navigate to="/today" replace />} />
    </Routes>
  );
}
