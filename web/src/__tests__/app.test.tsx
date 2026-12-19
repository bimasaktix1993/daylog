import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { setupServer } from "msw/node";
import { MemoryRouter } from "react-router-dom";
import { afterAll, afterEach, beforeAll, describe, expect, it } from "vitest";
import App from "../App";
import { AuthProvider, type AuthUser } from "../auth/AuthContext";

const server = setupServer(
  http.get("/api/v1/integrations/activities", () => HttpResponse.json({ items: [] })),
  http.get("/api/v1/integrations/context/sales/:nik", () =>
    HttpResponse.json({ leads: [], activities: [], upcoming_plans: [] }),
  ),
);

beforeAll(() => server.listen({ onUnhandledRequest: "error" }));
afterEach(() => server.resetHandlers());
afterAll(() => server.close());

function renderWithAuth(initialEntry: string, initialUser: AuthUser | null = null) {
  return render(
    <MemoryRouter initialEntries={[initialEntry]}>
      <AuthProvider initialUser={initialUser}>
        <App />
      </AuthProvider>
    </MemoryRouter>,
  );
}

describe("Daylog Web Foundation (Issue #15)", () => {
  it("logs in successfully with NIK and password and redirects to Today workspace", async () => {
    server.use(
      http.post("/api/v1/auth/login", () =>
        HttpResponse.json({
          user: {
            id: "u-1",
            employee_code: "NIK-001",
            full_name: "Budi Santoso",
            email: "budi@example.com",
            roles: ["member"],
            onboarded: true,
          },
        }),
      ),
    );

    const user = userEvent.setup();
    renderWithAuth("/login");

    await user.type(screen.getByLabelText(/NIK/i), "NIK-001");
    await user.type(screen.getByLabelText(/Password/i), "Rahasia123!");
    await user.click(screen.getByRole("button", { name: /^Masuk$/i }));

    await waitFor(() => {
      expect(screen.getByRole("heading", { name: /Daylog Hari Ini/i })).toBeInTheDocument();
    });
    expect(screen.getByText(/Budi Santoso/i)).toBeInTheDocument();
  });

  it("shows inactive account message when login fails due to deactivated account", async () => {
    server.use(
      http.post("/api/v1/auth/login", () =>
        HttpResponse.json(
          { code: "account_inactive", error: "Akun Anda sudah tidak aktif. Hubungi Administrator." },
          { status: 403 },
        ),
      ),
    );

    const user = userEvent.setup();
    renderWithAuth("/login");

    await user.type(screen.getByLabelText(/NIK/i), "NIK-999");
    await user.type(screen.getByLabelText(/Password/i), "Rahasia123!");
    await user.click(screen.getByRole("button", { name: /^Masuk$/i }));

    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent("Akun Anda sudah tidak aktif. Hubungi Administrator.");
  });

  it("blocks non-Admin user from accessing Admin routes with 403 message", () => {
    renderWithAuth("/admin/settings", {
      id: "u-1",
      employee_code: "NIK-001",
      full_name: "Budi Santoso",
      email: "budi@example.com",
      roles: ["member"],
      onboarded: true,
    });

    const alert = screen.getByRole("alert");
    expect(alert).toHaveTextContent("Anda tidak memiliki izin mengakses halaman ini.");
  });

  it("renders role-specific IA navigation items (hides Admin menu for Member, shows for Admin)", () => {
    const { unmount } = renderWithAuth("/today", {
      id: "u-1",
      employee_code: "NIK-001",
      full_name: "Budi Santoso",
      email: "budi@example.com",
      roles: ["member"],
      onboarded: true,
    });

    expect(screen.getByRole("link", { name: /Daylog Hari Ini/i })).toBeInTheDocument();
    expect(screen.getByRole("link", { name: /Riwayat Saya/i })).toBeInTheDocument();
    expect(screen.getByRole("link", { name: /Tim & Comparator/i })).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: /Audit Log & Monitoring/i })).not.toBeInTheDocument();

    unmount();

    renderWithAuth("/today", {
      id: "u-admin",
      employee_code: "NIK-000",
      full_name: "Siti Admin",
      email: "admin@example.com",
      roles: ["admin"],
      onboarded: true,
    });

    expect(screen.getByRole("link", { name: /Profil & Kalender Kerja/i })).toBeInTheDocument();
    expect(screen.getByRole("link", { name: /Audit Log & Monitoring/i })).toBeInTheDocument();
  });
});
