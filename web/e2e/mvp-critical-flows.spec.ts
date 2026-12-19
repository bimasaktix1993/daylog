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

async function mockAuthSession(page: Page, user: typeof MANAGER_USER | typeof MEMBER_USER) {
  await page.route("**/api/v1/auth/me", async (route) => {
    await route.fulfill({ json: user });
  });
  await page.route("**/api/v1/auth/login/local", async (route) => {
    await route.fulfill({ json: user });
  });
}

test.describe("MVP Critical Flows (US-01..05 & PRD Section 23 Edge Cases)", () => {
  test("US-01 & Edge Cases #1, #2, #3: Login, Diary save, offline draft, 401 re-login modal, and 409 conflict", async ({
    page,
  }) => {
    let authenticated = false;
    await page.route("**/api/v1/auth/me", async (route) => {
      if (!authenticated) {
        await route.fulfill({ status: 401, json: { error: "unauthorized" } });
      } else {
        await route.fulfill({ json: MEMBER_USER });
      }
    });
    await page.route("**/api/v1/auth/login/local", async (route) => {
      authenticated = true;
      await route.fulfill({ json: MEMBER_USER });
    });
    await page.route("**/api/v1/integrations/activities*", async (route) => {
      await route.fulfill({ json: { items: [] } });
    });
    await page.route("**/api/v1/integrations/context/sales/**", async (route) => {
      await route.fulfill({ json: { leads: [], activities: [], upcoming_plans: [] } });
    });

    await page.goto("/login");
    await page.getByLabel(/NIK/i).fill("NIK-001");
    await page.getByLabel(/Kata Sandi/i).fill("SandiAman123!");
    await page.getByRole("button", { name: /Masuk dengan NIK/i }).click();

    await expect(page).toHaveURL(/\/today/);
    const editor = page.getByLabel(/Isi Diary/i);
    await expect(editor).toBeVisible();

    // Edge Case #1: Offline draft saved locally with yellow warning banner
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
    await page.route("**/api/v1/diaries/*", async (route) => {
      await route.fulfill({ status: 401, json: { error: "unauthorized" } });
    });
    await page.getByRole("button", { name: /Simpan Draft/i }).click();
    await expect(page.getByRole("dialog", { name: /Sesi Berakhir/i })).toBeVisible();
    await expect(editor).toHaveValue("Catatan kerja harian offline");
    await page.getByRole("button", { name: /Tutup/i }).click();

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

  test("US-02: Comparator Screen 8 statuses, Team/Branch row, URL seed, 8-column cap, and Presentation Mode", async ({
    page,
  }) => {
    await mockAuthSession(page, MANAGER_USER);
    await page.route("**/api/v1/comparator*", async (route) => {
      await route.fulfill({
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

    await page.goto("/comparator?seed=99");
    await expect(page.getByRole("grid")).toBeVisible();
    await expect(page.getByText(/Terisi/i)).toBeVisible();
    await expect(page.getByText(/Belum Mengisi/i)).toBeVisible();
    await expect(page.getByText(/Draft \(Pribadi\)/i)).toBeVisible();
    await expect(page.getByText(/Cuti/i)).toBeVisible();
    await expect(page.getByText(/Libur/i)).toBeVisible();
    await expect(page.getByText(/Tidak Dijadwalkan/i)).toBeVisible();
    await expect(page.getByText(/Status Tidak Diketahui/i)).toBeVisible();
    await expect(page.getByText(/Hanya Aktivitas Integrasi/i)).toBeVisible();
    await expect(page.getByText(/Laporan Cabang Medan/i)).toBeVisible();
    await expect(page).toHaveURL(/seed=99/);

    // Cap at 8 columns
    const addBtn = page.getByRole("button", { name: /Tambah Hari Mundur/i });
    for (let i = 0; i < 6; i += 1) {
      await addBtn.click();
    }
    await expect(addBtn).toBeDisabled();

    // Fullscreen Presentation Mode toggle
    await page.getByRole("button", { name: /Mode Presentasi/i }).click();
    await expect(page.getByRole("button", { name: /Keluar Presentasi/i })).toBeVisible();
  });

  test("US-03, US-04, US-05 & Edge Case #18: Search, Dashboard, Admin Console, and 403 RBAC Guard for Member", async ({
    page,
  }) => {
    // 1. Member attempting to open /admin/settings must receive 403 Access Denied (anti-IDOR/RBAC)
    await mockAuthSession(page, MEMBER_USER);
    await page.goto("/admin/settings");
    await expect(page.getByText(/Anda tidak memiliki izin mengakses halaman ini\./i)).toBeVisible();

    // 2. Dashboard & Search for authenticated manager/admin
    await page.unroute("**/api/v1/auth/me");
    await mockAuthSession(page, MANAGER_USER);
    await page.route("**/api/v1/dashboard/member*", async (route) => {
      await route.fulfill({
        json: {
          compliance: { required_workdays: 10, compliant_days: 9, compliance_rate_percent: 90 },
        },
      });
    });
    await page.route("**/api/v1/search*", async (route) => {
      await route.fulfill({ json: { items: [] } });
    });

    await page.goto("/dashboard");
    await expect(page.getByText(/90%/)).toBeVisible();

    await page.goto("/admin/settings");
    await expect(page.getByRole("heading", { name: /Admin Console/i })).toBeVisible();
  });
});
