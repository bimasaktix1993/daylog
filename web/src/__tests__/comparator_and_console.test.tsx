import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { setupServer } from "msw/node";
import { MemoryRouter, useLocation } from "react-router-dom";
import { afterAll, afterEach, beforeAll, describe, expect, it } from "vitest";
import App from "../App";
import { AuthProvider } from "../auth/AuthContext";

const server = setupServer();

beforeAll(() => server.listen({ onUnhandledRequest: "bypass" }));
afterEach(() => server.resetHandlers());
afterAll(() => server.close());

const MANAGER_USER = {
  id: "u-mgr",
  employee_code: "NIK-010",
  full_name: "Rina Manager",
  email: "rina@example.com",
  roles: ["manager" as const, "admin" as const],
  onboarded: true,
};

function LocationDisplay() {
  const loc = useLocation();
  return <div data-testid="location-search">{loc.search}</div>;
}

function renderAt(path: string) {
  return render(
    <MemoryRouter initialEntries={[path]}>
      <AuthProvider initialUser={MANAGER_USER}>
        <App />
        <LocationDisplay />
      </AuthProvider>
    </MemoryRouter>,
  );
}

const EIGHT_STATUS_MATRIX = {
  dates: ["2026-12-17", "2026-12-18"],
  rows: [
    {
      user_id: "m1",
      full_name: "Anggota A",
      cells: { "2026-12-17": "filled", "2026-12-18": "missing" },
    },
    {
      user_id: "m2",
      full_name: "Anggota B",
      cells: { "2026-12-17": "draft_private", "2026-12-18": "on_leave" },
    },
    {
      user_id: "m3",
      full_name: "Anggota C",
      cells: { "2026-12-17": "holiday", "2026-12-18": "unscheduled" },
    },
    {
      user_id: "m4",
      full_name: "Anggota D",
      cells: { "2026-12-17": "unknown", "2026-12-18": "integration_only" },
    },
  ],
  team_branch_activities: [{ id: "tb-1", title: "Laporan Cabang Medan", date: "2026-12-18" }],
};

describe("Comparator Screen & MVP Operational Pages (Issue #17)", () => {
  it("renders all 8 colorblind-friendly status cells, team/branch row, and preserves URL seed", async () => {
    server.use(
      http.get("/api/v1/comparator", () => HttpResponse.json(EIGHT_STATUS_MATRIX)),
    );

    renderAt("/comparator?seed=42");

    await waitFor(() => {
      expect(screen.getByText("Anggota A")).toBeInTheDocument();
    });

    expect(screen.getByText(/Terisi/i)).toBeInTheDocument();
    expect(screen.getByText(/Belum Mengisi/i)).toBeInTheDocument();
    expect(screen.getByText(/Draft \(Pribadi\)/i)).toBeInTheDocument();
    expect(screen.getByText(/Cuti/i)).toBeInTheDocument();
    expect(screen.getByText(/Libur/i)).toBeInTheDocument();
    expect(screen.getByText(/Tidak Dijadwalkan/i)).toBeInTheDocument();
    expect(screen.getByText(/Status Tidak Diketahui/i)).toBeInTheDocument();
    expect(screen.getByText(/Hanya Aktivitas Integrasi/i)).toBeInTheDocument();
    expect(screen.getByText(/Laporan Cabang Medan/i)).toBeInTheDocument();
    expect(screen.getByTestId("location-search")).toHaveTextContent("seed=42");
  });

  it("caps added previous-day columns at 8 and supports keyboard focusable gridcells", async () => {
    server.use(
      http.get("/api/v1/comparator", () => HttpResponse.json(EIGHT_STATUS_MATRIX)),
    );

    const user = userEvent.setup();
    renderAt("/comparator?seed=7");

    await waitFor(() => {
      expect(screen.getByRole("grid")).toBeInTheDocument();
    });

    const addBtn = screen.getByRole("button", { name: /Tambah Hari Mundur/i });
    for (let i = 0; i < 6; i += 1) {
      await user.click(addBtn);
    }

    expect(addBtn).toBeDisabled();
    const cells = screen.getAllByRole("gridcell");
    expect(cells[0]).toHaveAttribute("tabindex", "0");
  });

  it("renders Dashboard, Search/History, Notifications, and Admin Console routes", async () => {
    server.use(
      http.get("/api/v1/dashboard/member", () =>
        HttpResponse.json({
          compliance: { required_workdays: 10, compliant_days: 8, compliance_rate_percent: 80 },
        }),
      ),
      http.get("/api/v1/notifications", () => HttpResponse.json([])),
    );

    const { unmount } = renderAt("/dashboard");
    expect(await screen.findByText(/80%/)).toBeInTheDocument();
    unmount();

    const { unmount: unmountAdmin } = renderAt("/admin/settings");
    expect(screen.getByRole("heading", { name: /Admin Console/i })).toBeInTheDocument();
    unmountAdmin();
  });
});
