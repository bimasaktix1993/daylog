import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { setupServer } from "msw/node";
import { MemoryRouter } from "react-router-dom";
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
  roles: ["manager" as const],
  onboarded: true,
};

function renderAt(path: string) {
  return render(
    <MemoryRouter initialEntries={[path]}>
      <AuthProvider initialUser={MANAGER_USER}>
        <App />
      </AuthProvider>
    </MemoryRouter>,
  );
}

describe("AI Comparator & AI Q&A (Issue #19)", () => {
  it("renders AI Q&A tab in Search page with separated Facts, AI Interpretation, and citations", async () => {
    server.use(
      http.post("/api/v1/ai/qa", () =>
        HttpResponse.json({
          label: "Dihasilkan AI",
          facts: [
            {
              source_id: "ent-1",
              entry_date: "2026-12-17",
              owner_name: "Budi",
              excerpt: "Blocker: menunggu approval QA.",
            },
          ],
          interpretation: "Pekerjaan deployment tertahan karena menunggu verifikasi QA.",
          citations: [{ source_id: "ent-1", entry_date: "2026-12-17", owner_name: "Budi" }],
        }),
      ),
    );

    const user = userEvent.setup();
    renderAt("/search");

    await user.click(screen.getByRole("tab", { name: /AI Q&A/i }));
    await user.type(
      screen.getByLabelText(/Pertanyaan bahasa alami/i),
      "Apa blocker utama minggu ini?",
    );
    await user.click(screen.getByRole("button", { name: /Tanya AI/i }));

    await waitFor(() => {
      expect(screen.getByText(/Fakta dari Entri Sumber/i)).toBeInTheDocument();
    });
    expect(screen.getByText(/Interpretasi AI/i)).toBeInTheDocument();
    expect(screen.getByText("Dihasilkan AI")).toBeInTheDocument();
    expect(screen.getByText(/Blocker: menunggu approval QA\./i)).toBeInTheDocument();
    expect(screen.getAllByText(/2026-12-17/).length).toBeGreaterThanOrEqual(2);
  });

  it("renders AI Comparator plan-vs-actual, carry-over, and recurring blocker insights", async () => {
    server.use(
      http.get("/api/v1/comparator", () =>
        HttpResponse.json({
          dates: ["2026-12-17", "2026-12-18"],
          rows: [
            {
              user_id: "m1",
              full_name: "Anggota A",
              cells: { "2026-12-17": "filled", "2026-12-18": "filled" },
            },
          ],
          team_branch_activities: [],
        }),
      ),
      http.post("/api/v1/ai/comparator", () =>
        HttpResponse.json({
          label: "Dihasilkan AI",
          interpretation: "Ada 1 tugas tertunda lintas hari.",
          carry_overs: ["deploy billing"],
          blockers: ["menunggu approval QA"],
          recurring_tasks: ["deploy billing"],
          citations: [{ source_id: "ent-1", entry_date: "2026-12-17", owner_name: "Anggota A" }],
        }),
      ),
    );

    const user = userEvent.setup();
    renderAt("/comparator?seed=42");

    await waitFor(() => {
      expect(screen.getByRole("grid")).toBeInTheDocument();
    });

    await user.click(screen.getByRole("button", { name: /Analisis AI Comparator/i }));
    await waitFor(() => {
      expect(screen.getByText(/Carry-over/i)).toBeInTheDocument();
    });
    expect(screen.getByText(/menunggu approval QA/i)).toBeInTheDocument();
    expect(screen.getByText(/Tugas Berulang Tanpa Progres/i)).toBeInTheDocument();
  });
});
