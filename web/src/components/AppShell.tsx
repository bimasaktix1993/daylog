import { useState } from "react";
import { NavLink, Outlet } from "react-router-dom";
import { useAuth } from "../auth/AuthContext";

const PRIMARY_NAV = [
  { to: "/today", label: "Daylog Hari Ini" },
  { to: "/history", label: "Riwayat Saya" },
  { to: "/comparator", label: "Tim & Comparator" },
  { to: "/search", label: "Pencarian" },
  { to: "/dashboard", label: "Dashboard" },
  { to: "/notifications", label: "Notifikasi & Pengaturan" },
];

const ADMIN_NAV = [
  { to: "/admin/settings", label: "Profil & Kalender Kerja" },
  { to: "/admin/users", label: "Pengguna, Tim & Hak Akses" },
  { to: "/admin/templates", label: "Template Daylog" },
  { to: "/admin/integrations", label: "Integrasi Eksternal" },
  { to: "/admin/ai", label: "AI, Voice & MCP Settings" },
  { to: "/admin/security", label: "Identitas & Keamanan" },
  { to: "/admin/logs", label: "Audit Log & Monitoring" },
];

export function AppShell() {
  const { user, hasRole, logout } = useAuth();
  const isAdmin = hasRole("admin");
  const [mobileMenuOpen, setMobileMenuOpen] = useState(false);

  return (
    <div className="app-layout">
      <a href="#main-content" className="skip-link">
        Lewati ke konten utama
      </a>

      <header className="mobile-topbar">
        <div className="brand">Daylog</div>
        <button
          type="button"
          className="btn-secondary text-sm"
          aria-expanded={mobileMenuOpen}
          aria-controls="daylog-sidebar"
          aria-label={mobileMenuOpen ? "Tutup menu navigasi" : "Buka menu navigasi"}
          onClick={() => setMobileMenuOpen((open) => !open)}
        >
          {mobileMenuOpen ? "Tutup Menu" : "Menu"}
        </button>
      </header>

      <aside
        id="daylog-sidebar"
        className={`sidebar ${mobileMenuOpen ? "" : "sidebar-collapsed"}`}
        aria-label="Navigasi Daylog"
      >
        <div className="brand hidden lg:block">Daylog</div>

        <nav aria-label="Navigasi Utama">
          <ul className="nav-list">
            {PRIMARY_NAV.map((item) => (
              <li key={item.to}>
                <NavLink
                  to={item.to}
                  onClick={() => setMobileMenuOpen(false)}
                  className={({ isActive }) => (isActive ? "nav-link active" : "nav-link")}
                >
                  {item.label}
                </NavLink>
              </li>
            ))}
          </ul>
        </nav>

        {isAdmin && (
          <nav aria-label="Navigasi Administrator" className="admin-nav">
            <h2 className="nav-section-title">Administrator</h2>
            <ul className="nav-list">
              {ADMIN_NAV.map((item) => (
                <li key={item.to}>
                  <NavLink
                    to={item.to}
                    onClick={() => setMobileMenuOpen(false)}
                    className={({ isActive }) => (isActive ? "nav-link active" : "nav-link")}
                  >
                    {item.label}
                  </NavLink>
                </li>
              ))}
            </ul>
          </nav>
        )}

        <div className="sidebar-footer">
          <div className="user-summary">
            <strong>{user?.full_name}</strong>
            <span>{user?.employee_code}</span>
          </div>
          <button type="button" className="btn-secondary" onClick={logout}>
            Keluar
          </button>
        </div>
      </aside>

      <main id="main-content" className="main-content">
        <Outlet />
      </main>
    </div>
  );
}
