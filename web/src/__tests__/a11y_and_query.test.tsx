import { QueryClientProvider } from "@tanstack/react-query";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { MemoryRouter } from "react-router-dom";
import { afterEach, describe, expect, it, vi } from "vitest";
import { createDaylogQueryClient } from "../api/queryClient";
import App from "../App";
import { AuthProvider } from "../auth/AuthContext";
import {
  COMPARATOR_STATUS_META,
  type CellStatus,
} from "../components/comparator/comparatorStatus";
import { ComparatorPage } from "../pages/ComparatorPage";
import { DashboardPage } from "../pages/DashboardPage";

function hexToRgb(hex: string): [number, number, number] {
  const clean = hex.replace("#", "");
  return [
    parseInt(clean.slice(0, 2), 16) / 255,
    parseInt(clean.slice(2, 4), 16) / 255,
    parseInt(clean.slice(4, 6), 16) / 255,
  ];
}

function relativeLuminance(hex: string): number {
  const [r, g, b] = hexToRgb(hex).map((c) =>
    c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4,
  );
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

function contrastRatio(hexA: string, hexB: string): number {
  const l1 = relativeLuminance(hexA);
  const l2 = relativeLuminance(hexB);
  const lighter = Math.max(l1, l2);
  const darker = Math.min(l1, l2);
  return (lighter + 0.05) / (darker + 0.05);
}

describe("WCAG 2.1 AA Comparator, Responsive A11y, and TanStack Query (Issue #71)", () => {
  afterEach(() => {
    vi.restoreAllMocks();
  });

  it("ensures all 8 Comparator status tokens meet WCAG 2.1 Level AA contrast (>= 4.5:1) with icon + text", () => {
    const statuses = Object.keys(COMPARATOR_STATUS_META) as CellStatus[];
    expect(statuses).toHaveLength(8);

    for (const status of statuses) {
      const meta = COMPARATOR_STATUS_META[status];
      expect(meta.icon.trim().length).toBeGreaterThan(0);
      expect(meta.label.trim().length).toBeGreaterThan(0);
      expect(contrastRatio(meta.fgHex, meta.bgHex)).toBeGreaterThanOrEqual(4.5);
    }
  });

  it("supports keyboard grid navigation, explicit aria-labels, and fullscreen presentation mode with Escape exit", async () => {
    vi.spyOn(globalThis, "fetch").mockResolvedValue(
      new Response(
        JSON.stringify({
          dates: ["2026-04-06", "2026-04-07"],
          rows: [
            {
              user_id: "u1",
              full_name: "Andi Pratama",
              cells: { "2026-04-06": "filled", "2026-04-07": "missing" },
            },
            {
              user_id: "u2",
              full_name: "Budi Santoso",
              cells: { "2026-04-06": "on_leave", "2026-04-07": "integration_only" },
            },
          ],
          team_branch_activities: [],
        }),
        { status: 200 },
      ),
    );

    render(
      <MemoryRouter initialEntries={["/comparator?seed=1"]}>
        <ComparatorPage />
      </MemoryRouter>,
    );

    const grid = await screen.findByRole("grid", { name: /matriks comparator/i });
    expect(grid).toBeInTheDocument();

    const cell00 = screen.getByRole("gridcell", { name: "Andi Pratama, 2026-04-06: Terisi" });
    const cell01 = screen.getByRole("gridcell", {
      name: "Andi Pratama, 2026-04-07: Belum Mengisi",
    });
    const cell10 = screen.getByRole("gridcell", { name: "Budi Santoso, 2026-04-06: Cuti" });
    const cell11 = screen.getByRole("gridcell", {
      name: "Budi Santoso, 2026-04-07: Hanya Aktivitas Integrasi",
    });

    cell00.focus();
    expect(document.activeElement).toBe(cell00);

    fireEvent.keyDown(cell00, { key: "ArrowRight" });
    expect(document.activeElement).toBe(cell01);

    fireEvent.keyDown(cell01, { key: "ArrowDown" });
    expect(document.activeElement).toBe(cell11);

    fireEvent.keyDown(cell11, { key: "ArrowLeft" });
    expect(document.activeElement).toBe(cell10);

    fireEvent.keyDown(cell10, { key: "ArrowUp" });
    expect(document.activeElement).toBe(cell00);

    fireEvent.keyDown(cell00, { key: "End" });
    expect(document.activeElement).toBe(cell01);

    fireEvent.keyDown(cell01, { key: "Home" });
    expect(document.activeElement).toBe(cell00);

    const toggleBtn = screen.getByRole("button", { name: /mode presentasi/i });
    expect(toggleBtn).toHaveAttribute("aria-pressed", "false");

    fireEvent.click(toggleBtn);
    const exitBtn = screen.getByRole("button", { name: /keluar presentasi/i });
    expect(exitBtn).toHaveAttribute("aria-pressed", "true");
    const section = grid.closest("section");
    expect(section).toHaveAttribute("data-presentation", "true");
    expect(section).toHaveClass("presentation-mode");

    fireEvent.keyDown(window, { key: "Escape" });
    await waitFor(() => {
      expect(section).toHaveAttribute("data-presentation", "false");
    });
  });

  it("toggles responsive mobile navigation drawer with accessible aria-expanded state", async () => {
    vi.spyOn(globalThis, "fetch").mockImplementation(async (input) => {
      const url = String(input);
      if (url.includes("/api/v1/diary/activities")) {
        return new Response(JSON.stringify({ items: [] }), { status: 200 });
      }
      if (url.includes("/api/v1/integrations/sales/context")) {
        return new Response(
          JSON.stringify({ leads: [], activities: [], upcoming_plans: [] }),
          { status: 200 },
        );
      }
      return new Response("{}", { status: 200 });
    });

    render(
      <MemoryRouter initialEntries={["/today"]}>
        <AuthProvider
          initialUser={{
            id: "u1",
            employee_code: "EMP001",
            full_name: "Andi Pratama",
            email: "andi@daylog.test",
            roles: ["member"],
            onboarded: true,
          }}
        >
          <App />
        </AuthProvider>
      </MemoryRouter>,
    );

    const menuBtn = await screen.findByRole("button", { name: /buka menu navigasi/i });
    expect(menuBtn).toHaveAttribute("aria-expanded", "false");
    expect(menuBtn).toHaveAttribute("aria-controls", "daylog-sidebar");

    const sidebar = document.getElementById("daylog-sidebar");
    expect(sidebar).toHaveClass("sidebar-collapsed");

    fireEvent.click(menuBtn);
    expect(menuBtn).toHaveAttribute("aria-expanded", "true");
    expect(sidebar).not.toHaveClass("sidebar-collapsed");
  });

  it("caches Dashboard compliance query across remounts via TanStack Query", async () => {
    const fetchMock = vi.spyOn(globalThis, "fetch").mockResolvedValue(
      new Response(
        JSON.stringify({
          compliance: {
            required_workdays: 10,
            compliant_days: 9,
            compliance_rate_percent: 90,
          },
        }),
        { status: 200 },
      ),
    );

    const client = createDaylogQueryClient();
    const first = render(
      <QueryClientProvider client={client}>
        <DashboardPage />
      </QueryClientProvider>,
    );

    expect(await screen.findByText("90%")).toBeInTheDocument();
    expect(fetchMock).toHaveBeenCalledTimes(1);
    first.unmount();

    render(
      <QueryClientProvider client={client}>
        <DashboardPage />
      </QueryClientProvider>,
    );

    expect(await screen.findByText("90%")).toBeInTheDocument();
    expect(fetchMock).toHaveBeenCalledTimes(1);
  });
});
