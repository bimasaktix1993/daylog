import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { AdminConsolePage } from "../pages/AdminConsolePage";

describe("Standalone Identity Mode 3 (Issue #22)", () => {
  afterEach(() => {
    vi.restoreAllMocks();
  });

  it("allows enabling Mode 3 invitation-only, inviting by email, and adding manual branch", async () => {
    const fetchMock = vi.spyOn(globalThis, "fetch").mockImplementation(async (input) => {
      const url = String(input);
      if (url.endsWith("/api/v1/admin/standalone/mode")) {
        return new Response(
          JSON.stringify({ identity_mode: "standalone", google_signup_policy: "invitation_only" }),
          { status: 200 },
        );
      }
      if (url.endsWith("/api/v1/admin/standalone/invitations")) {
        return new Response(JSON.stringify({ status: "pending" }), { status: 201 });
      }
      if (url.endsWith("/api/v1/admin/standalone/units")) {
        return new Response(JSON.stringify({ id: "u-1" }), { status: 201 });
      }
      return new Response("{}", { status: 404 });
    });

    render(<AdminConsolePage />);

    fireEvent.click(screen.getByRole("tab", { name: /mode standalone/i }));
    expect(screen.getByText(/invitation-only/i)).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: /aktifkan mode standalone/i }));
    await waitFor(() => {
      expect(screen.getByText(/mode 3 \(standalone\) aktif/i)).toBeInTheDocument();
    });

    fireEvent.change(screen.getByLabelText(/email undangan/i), {
      target: { value: "sari@standalone.test" },
    });
    fireEvent.change(screen.getByLabelText(/nama lengkap/i), {
      target: { value: "Sari Wulandari" },
    });
    fireEvent.click(screen.getByRole("button", { name: /kirim undangan/i }));

    await waitFor(() => {
      expect(screen.getByText(/undangan terkirim/i)).toBeInTheDocument();
    });

    fireEvent.change(screen.getByLabelText(/nama unit organisasi/i), {
      target: { value: "Kantor Pusat Medan" },
    });
    fireEvent.click(screen.getByRole("button", { name: /tambah unit/i }));

    await waitFor(() => {
      expect(screen.getByText(/unit organisasi ditambahkan/i)).toBeInTheDocument();
    });

    expect(fetchMock).toHaveBeenCalledTimes(3);
  });
});
