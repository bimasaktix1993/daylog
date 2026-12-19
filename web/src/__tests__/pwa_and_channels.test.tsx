import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { NotificationsPage } from "../pages/NotificationsPage";

describe("PWA Web Push & Multi-Channel Preferences (Issue #21)", () => {
  afterEach(() => {
    vi.restoreAllMocks();
  });

  it("loads and saves opt-in/opt-out preferences for Web Push, WhatsApp, and Company Chat", async () => {
    const fetchMock = vi.spyOn(globalThis, "fetch").mockImplementation(async (input, init) => {
      const url = String(input);
      if (url.endsWith("/api/v1/notifications")) {
        return new Response(JSON.stringify([]), { status: 200 });
      }
      if (url.endsWith("/api/v1/notifications/channels") && (!init?.method || init.method === "GET")) {
        return new Response(
          JSON.stringify({
            email_enabled: true,
            web_push_enabled: false,
            whatsapp_enabled: false,
            company_chat_enabled: true,
            whatsapp_number: "",
            chat_user_id: "chat-01",
          }),
          { status: 200 },
        );
      }
      if (url.endsWith("/api/v1/notifications/channels") && init?.method === "PUT") {
        return new Response(init.body, { status: 200 });
      }
      return new Response("{}", { status: 404 });
    });

    render(<NotificationsPage />);

    const webPushCheckbox = await screen.findByLabelText(/web push/i);
    const whatsappCheckbox = screen.getByLabelText(/^whatsapp$/i);
    const chatCheckbox = screen.getByLabelText(/chat perusahaan/i);

    expect(webPushCheckbox).not.toBeChecked();
    expect(whatsappCheckbox).not.toBeChecked();
    await waitFor(() => expect(chatCheckbox).toBeChecked());

    fireEvent.click(webPushCheckbox);
    fireEvent.click(whatsappCheckbox);
    fireEvent.change(screen.getByLabelText(/nomor whatsapp/i), {
      target: { value: "+6281234567890" },
    });
    fireEvent.click(screen.getByRole("button", { name: /simpan preferensi kanal/i }));

    await waitFor(() => {
      expect(screen.getByText(/preferensi kanal tersimpan/i)).toBeInTheDocument();
    });

    const putCall = fetchMock.mock.calls.find(
      ([url, init]) => String(url).endsWith("/api/v1/notifications/channels") && init?.method === "PUT",
    );
    expect(putCall).toBeTruthy();
    const sent = JSON.parse(String(putCall?.[1]?.body));
    expect(sent.web_push_enabled).toBe(true);
    expect(sent.whatsapp_enabled).toBe(true);
    expect(sent.whatsapp_number).toBe("+6281234567890");
    expect(sent.company_chat_enabled).toBe(true);
  });
});
