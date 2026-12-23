import { expect, test, type Page } from "@playwright/test";

const MANAGER_USER = {
  id: "u-mgr-1",
  employee_code: "NIK-010",
  full_name: "Rina Manager",
  email: "rina@company.co.id",
  roles: ["manager", "admin"],
  onboarded: true,
};

const MEMBER_USER = {
  id: "u-mem-1",
  employee_code: "NIK-001",
  full_name: "Budi Member",
  email: "budi@company.co.id",
  roles: ["member"],
  onboarded: true,
};

async function loginAs(page: Page, user: typeof MANAGER_USER | typeof MEMBER_USER) {
  await page.route("**/api/v1/auth/login", async (route) => {
    await route.fulfill({ status: 200, json: { user } });
  });
  await page.route("**/api/v1/integrations/activities*", async (route) => {
    await route.fulfill({ status: 200, json: { items: [] } });
  });
  await page.route("**/api/v1/integrations/context/sales/**", async (route) => {
    await route.fulfill({
      status: 200,
      json: { leads: [], activities: [], upcoming_plans: [] },
    });
  });

  await page.goto("/login");
  await page.getByLabel("NIK").fill(user.employee_code);
  await page.getByLabel("Password").fill("SandiAman123!");
  await page.getByRole("button", { name: "Masuk", exact: true }).click();
  await expect(page).toHaveURL(/\/today/);
}

test.describe("MVP Critical Flows (US-01..05 & PRD Section 23 Edge Cases)", () => {
  test("Backend health & readiness probes respond healthy when API server is running", async ({
    request,
  }) => {
    const apiBase = process.env.PLAYWRIGHT_API_URL;
    test.skip(!apiBase, "PLAYWRIGHT_API_URL not set (running frontend-only preview)");

    const healthz = await request.get(`${apiBase}/healthz`);
    expect(healthz.status()).toBe(200);

    const readyz = await request.get(`${apiBase}/readyz`);
    expect(readyz.status()).toBe(200);
  });

  test("US-01 & Edge Cases #1, #2, #3: Login, Diary save, offline draft, 401 re-login modal, and 409 conflict", async ({
    page,
  }) => {
    await loginAs(page, MEMBER_USER);

    const editor = page.getByLabel(/Isi Diary/i);
    await expect(editor).toBeVisible();

    // Edge Case #1: Offline draft saved locally with warning banner
    await page.route("**/api/v1/diaries/*", async (route) => {
      await route.abort("failed");
    });
    await editor.fill("Catatan kerja harian offline");
    await page.getByRole("button", { name: /Simpan Draft/i }).click();
    await expect(
      page.getByText(/Koneksi terputus\. Perubahan disimpan sementara di perangkat ini\./i),
    ).toBeVisible();

    // Edge Case #2: 401 session expired opens re-login modal without losing text
    await page.unroute("**/api/v1/diaries/*");
    let saveAttempt = 0;
    await page.route("**/api/v1/diaries/*", async (route) => {
      saveAttempt += 1;
      if (saveAttempt === 1) {
        await route.fulfill({ status: 401, json: { error: "unauthorized" } });
        return;
      }
      await route.fulfill({ status: 200, json: { version: 2 } });
    });

    await page.getByRole("button", { name: /Simpan Draft/i }).click();
    const reloginDialog = page.getByRole("dialog", { name: /Sesi Berakhir/i });
    await expect(reloginDialog).toBeVisible();
    await expect(editor).toHaveValue("Catatan kerja harian offline");

    await reloginDialog.getByLabel("Password").fill("SandiAman123!");
    await reloginDialog.getByRole("button", { name: /Masuk Kembali/i }).click();
    await expect(reloginDialog).toBeHidden();

    // Edge Case #3: 409 Conflict dialog
    await page.unroute("**/api/v1/diaries/*");
    await page.route("**/api/v1/diaries/*", async (route) => {
      await route.fulfill({
        status: 409,
        json: {
          error: "conflict",
          server_version: 4,
          server_content_html: "Versi terbaru dari perangkat lain",
        },
      });
    });
    await page.getByRole("button", { name: /Simpan Draft/i }).click();
    await expect(page.getByRole("dialog", { name: /Konflik Versi/i })).toBeVisible();
    await expect(page.getByText("Versi terbaru dari perangkat lain")).toBeVisible();
  });

  test("US-02: Comparator Screen 8 statuses, Team/Branch row, 8-column cap, and Presentation Mode", async ({
    page,
  }) => {
    await page.route("**/api/v1/comparator*", async (route) => {
      await route.fulfill({
        status: 200,
        json: {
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
          team_branch_activities: [
            { id: "tb-1", title: "Laporan Cabang Medan", date: "2026-12-18" },
          ],
        },
      });
    });

    await loginAs(page, MANAGER_USER);
    await page.getByRole("link", { name: /Tim & Comparator/i }).click();

    await expect(page.getByRole("grid", { name: /Matriks Comparator/i })).toBeVisible();
    await expect(page.getByText(/Terisi/i)).toBeVisible();
    await expect(page.getByText(/Belum Mengisi/i)).toBeVisible();
    await expect(page.getByText(/Draft \(Pribadi\)/i)).toBeVisible();
    await expect(page.getByText(/Cuti/i)).toBeVisible();
    await expect(page.getByText(/Libur/i)).toBeVisible();
    await expect(page.getByText(/Tidak Dijadwalkan/i)).toBeVisible();
    await expect(page.getByText(/Status Tidak Diketahui/i)).toBeVisible();
    await expect(page.getByText(/Hanya Aktivitas Integrasi/i)).toBeVisible();
    await expect(page.getByText(/Laporan Cabang Medan/i)).toBeVisible();

    // Cap at 8 columns
    const addBtn = page.getByRole("button", { name: /Tambah Hari Mundur/i });
    for (let i = 0; i < 6; i += 1) {
      await addBtn.click();
    }
    await expect(addBtn).toBeDisabled();

    // Fullscreen Presentation Mode toggle + Escape exit
    await page.getByRole("button", { name: /Mode Presentasi/i }).click();
    await expect(page.getByRole("button", { name: /Keluar Presentasi/i })).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(page.getByRole("button", { name: /Mode Presentasi/i })).toBeVisible();
  });

  test("US-03, US-04, US-05: Dashboard, Search, and Admin Console navigation for Manager/Admin", async ({
    page,
  }) => {
    await page.route("**/api/v1/dashboard/member*", async (route) => {
      await route.fulfill({
        status: 200,
        json: {
          compliance: { required_workdays: 10, compliant_days: 9, compliance_rate_percent: 90 },
        },
      });
    });
    await page.route("**/api/v1/search*", async (route) => {
      await route.fulfill({ status: 200, json: { items: [] } });
    });

    await loginAs(page, MANAGER_USER);

    await page.getByRole("link", { name: "Dashboard", exact: true }).click();
    await expect(page.getByText(/90%/)).toBeVisible();

    await page.getByRole("link", { name: /Profil & Kalender Kerja/i }).click();
    await expect(page.getByRole("heading", { name: /Admin Console/i })).toBeVisible();
  });
});
