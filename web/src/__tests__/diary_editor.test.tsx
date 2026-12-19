import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { setupServer } from "msw/node";
import { MemoryRouter } from "react-router-dom";
import { afterAll, afterEach, beforeAll, describe, expect, it } from "vitest";
import App from "../App";
import { AuthProvider } from "../auth/AuthContext";
import { loadLocalDraft } from "../diary/draftStore";

const server = setupServer();

beforeAll(() => server.listen({ onUnhandledRequest: "bypass" }));
afterEach(() => {
  server.resetHandlers();
  window.localStorage.clear();
});
afterAll(() => server.close());

const MEMBER_USER = {
  id: "u-1",
  employee_code: "NIK-001",
  full_name: "Budi Santoso",
  email: "budi@example.com",
  roles: ["member" as const],
  onboarded: true,
};

function renderToday() {
  return render(
    <MemoryRouter initialEntries={["/today"]}>
      <AuthProvider initialUser={MEMBER_USER}>
        <App />
      </AuthProvider>
    </MemoryRouter>,
  );
}

describe("Diary Editor (Issue #16)", () => {
  it("saves draft locally and shows offline banner when network fails during save", async () => {
    server.use(
      http.put("/api/v1/diaries/:date", () => HttpResponse.error()),
      http.get("/api/v1/integrations/activities", () => HttpResponse.json({ items: [] })),
      http.get("/api/v1/integrations/context/sales/:nik", () =>
        HttpResponse.json({ leads: [], activities: [], upcoming_plans: [] }),
      ),
    );

    const user = userEvent.setup();
    renderToday();

    const editor = screen.getByLabelText(/Isi Diary/i);
    await user.type(editor, "Catatan offline penting");
    await user.click(screen.getByRole("button", { name: /Simpan Draft/i }));

    await waitFor(() => {
      expect(
        screen.getByText(/Koneksi terputus\. Perubahan disimpan sementara di perangkat ini\./i),
      ).toBeInTheDocument();
    });

    const todayKey = new Date().toISOString().slice(0, 10);
    const localDraft = loadLocalDraft(todayKey);
    expect(localDraft?.contentHtml).toContain("Catatan offline penting");
  });

  it("shows re-login modal on 401 without losing draft text", async () => {
    server.use(
      http.put("/api/v1/diaries/:date", () =>
        HttpResponse.json({ error: "unauthorized" }, { status: 401 }),
      ),
      http.get("/api/v1/integrations/activities", () => HttpResponse.json({ items: [] })),
      http.get("/api/v1/integrations/context/sales/:nik", () =>
        HttpResponse.json({ leads: [], activities: [], upcoming_plans: [] }),
      ),
    );

    const user = userEvent.setup();
    renderToday();

    const editor = screen.getByLabelText(/Isi Diary/i);
    await user.type(editor, "Draft sebelum sesi habis");
    await user.click(screen.getByRole("button", { name: /Simpan Draft/i }));

    await waitFor(() => {
      expect(screen.getByRole("dialog", { name: /Sesi Berakhir/i })).toBeInTheDocument();
    });
    expect(editor).toHaveValue("Draft sebelum sesi habis");
  });

  it("opens 409 conflict resolution dialog when server has a newer version", async () => {
    server.use(
      http.put("/api/v1/diaries/:date", () =>
        HttpResponse.json(
          {
            error: "conflict",
            server_version: 3,
            server_content_html: "Versi terbaru dari perangkat lain",
          },
          { status: 409 },
        ),
      ),
      http.get("/api/v1/integrations/activities", () => HttpResponse.json({ items: [] })),
      http.get("/api/v1/integrations/context/sales/:nik", () =>
        HttpResponse.json({ leads: [], activities: [], upcoming_plans: [] }),
      ),
    );

    const user = userEvent.setup();
    renderToday();

    await user.type(screen.getByLabelText(/Isi Diary/i), "Draft lokal saya");
    await user.click(screen.getByRole("button", { name: /Simpan Draft/i }));

    const dialog = await screen.findByRole("dialog", { name: /Konflik Versi/i });
    expect(dialog).toHaveTextContent(
      "Daylog diperbarui dari perangkat lain. Bandingkan versi sebelum menyimpan.",
    );
    expect(dialog).toHaveTextContent("Versi terbaru dari perangkat lain");
  });

  it("shows AI preview with 'Dihasilkan AI' label, supports Tolak and Terapkan, and falls back on 503", async () => {
    server.use(
      http.get("/api/v1/integrations/activities", () => HttpResponse.json({ items: [] })),
      http.get("/api/v1/integrations/context/sales/:nik", () =>
        HttpResponse.json({ leads: [], activities: [], upcoming_plans: [] }),
      ),
      http.post("/api/v1/ai/writing", () =>
        HttpResponse.json({
          generation_id: "gen-1",
          label: "Dihasilkan AI",
          auto_applied: false,
          content: "Selesai: rapikan modul auth.",
        }),
      ),
    );

    const user = userEvent.setup();
    renderToday();

    const editor = screen.getByLabelText(/Isi Diary/i);
    await user.type(editor, "rapikan auth");
    await user.click(screen.getByRole("button", { name: /Rapikan dengan AI/i }));

    expect(await screen.findByText("Dihasilkan AI")).toBeInTheDocument();
    expect(screen.getByText("Selesai: rapikan modul auth.")).toBeInTheDocument();

    // Tolak keeps original editor text untouched
    await user.click(screen.getByRole("button", { name: /^Tolak$/i }));
    expect(editor).toHaveValue("rapikan auth");

    // Re-request and Terapkan explicitly applies AI output
    await user.click(screen.getByRole("button", { name: /Rapikan dengan AI/i }));
    await screen.findByText("Dihasilkan AI");
    await user.click(screen.getByRole("button", { name: /^Terapkan$/i }));
    expect(editor).toHaveValue("Selesai: rapikan modul auth.");

    // AI provider 503 fallback (Edge Case #16)
    server.use(
      http.post("/api/v1/ai/writing", () =>
        HttpResponse.json({ error: "unavailable" }, { status: 503 }),
      ),
    );
    await user.click(screen.getByRole("button", { name: /Rapikan dengan AI/i }));
    expect(
      await screen.findByText(
        /Layanan AI sedang tidak tersedia\. Anda tetap dapat menulis secara manual\./i,
      ),
    ).toBeInTheDocument();
  });
});
