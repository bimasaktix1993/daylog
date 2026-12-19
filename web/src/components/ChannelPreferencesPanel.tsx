import { useEffect, useState } from "react";
import { ErrorState, SuccessState } from "./StateViews";

interface ChannelPreferencesDto {
  email_enabled: boolean;
  web_push_enabled: boolean;
  whatsapp_enabled: boolean;
  company_chat_enabled: boolean;
  whatsapp_number: string;
  chat_user_id: string;
}

const DEFAULT_PREFS: ChannelPreferencesDto = {
  email_enabled: true,
  web_push_enabled: false,
  whatsapp_enabled: false,
  company_chat_enabled: false,
  whatsapp_number: "",
  chat_user_id: "",
};

export function ChannelPreferencesPanel() {
  const [prefs, setPrefs] = useState<ChannelPreferencesDto>(DEFAULT_PREFS);
  const [statusMessage, setStatusMessage] = useState<string | null>(null);
  const [errorMessage, setErrorMessage] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    fetch("/api/v1/notifications/channels", { credentials: "include" })
      .then((r) => (r.ok ? r.json() : DEFAULT_PREFS))
      .then((data: Partial<ChannelPreferencesDto>) => {
        setPrefs({
          email_enabled: data.email_enabled ?? true,
          web_push_enabled: data.web_push_enabled ?? false,
          whatsapp_enabled: data.whatsapp_enabled ?? false,
          company_chat_enabled: data.company_chat_enabled ?? false,
          whatsapp_number: data.whatsapp_number ?? "",
          chat_user_id: data.chat_user_id ?? "",
        });
      })
      .catch(() => {
        setPrefs(DEFAULT_PREFS);
      });
  }, []);

  async function handleSave() {
    setSaving(true);
    setStatusMessage(null);
    setErrorMessage(null);
    try {
      const resp = await fetch("/api/v1/notifications/channels", {
        method: "PUT",
        credentials: "include",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify(prefs),
      });
      if (!resp.ok) {
        throw new Error("Gagal menyimpan preferensi kanal.");
      }
      setStatusMessage("Preferensi kanal tersimpan.");
    } catch (err) {
      setErrorMessage(err instanceof Error ? err.message : "Gagal menyimpan preferensi kanal.");
    } finally {
      setSaving(false);
    }
  }

  return (
    <section className="card" aria-label="Preferensi Kanal Notifikasi">
      <h2>Kanal Notifikasi Tambahan (Opt-In / Opt-Out)</h2>
      {statusMessage && <SuccessState message={statusMessage} />}
      {errorMessage && <ErrorState message={errorMessage} />}

      <div className="checkbox-list">
        <label>
          <input
            type="checkbox"
            checked={prefs.web_push_enabled}
            onChange={(e) => setPrefs((p) => ({ ...p, web_push_enabled: e.target.checked }))}
          />{" "}
          Web Push (PWA)
        </label>

        <label>
          <input
            type="checkbox"
            checked={prefs.whatsapp_enabled}
            onChange={(e) => setPrefs((p) => ({ ...p, whatsapp_enabled: e.target.checked }))}
          />{" "}
          WhatsApp
        </label>

        <label>
          <input
            type="checkbox"
            checked={prefs.company_chat_enabled}
            onChange={(e) => setPrefs((p) => ({ ...p, company_chat_enabled: e.target.checked }))}
          />{" "}
          Chat Perusahaan
        </label>
      </div>

      <div className="form-group">
        <label htmlFor="whatsapp-number">Nomor WhatsApp</label>
        <input
          id="whatsapp-number"
          type="tel"
          placeholder="+6281234567890"
          value={prefs.whatsapp_number}
          onChange={(e) => setPrefs((p) => ({ ...p, whatsapp_number: e.target.value }))}
        />
      </div>

      <div className="action-row">
        <button
          type="button"
          className="btn-primary"
          disabled={saving}
          onClick={() => void handleSave()}
        >
          Simpan Preferensi Kanal
        </button>
      </div>
    </section>
  );
}
