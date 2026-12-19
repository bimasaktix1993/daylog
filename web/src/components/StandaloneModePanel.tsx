import { useState } from "react";
import { ErrorState, SuccessState } from "./StateViews";

export function StandaloneModePanel() {
  const [statusMessage, setStatusMessage] = useState<string | null>(null);
  const [errorMessage, setErrorMessage] = useState<string | null>(null);
  const [email, setEmail] = useState("");
  const [fullName, setFullName] = useState("");
  const [unitType, setUnitType] = useState<"branch" | "department" | "division">("branch");
  const [unitName, setUnitName] = useState("");

  async function enableStandaloneMode() {
    setStatusMessage(null);
    setErrorMessage(null);
    try {
      const resp = await fetch("/api/v1/admin/standalone/mode", {
        method: "POST",
        credentials: "include",
      });
      if (!resp.ok) throw new Error("Gagal mengaktifkan Mode Standalone.");
      setStatusMessage("Mode 3 (Standalone) aktif dengan kebijakan Google Sign-In Invitation-Only.");
    } catch (err) {
      setErrorMessage(err instanceof Error ? err.message : "Gagal mengaktifkan Mode Standalone.");
    }
  }

  async function sendInvitation() {
    setStatusMessage(null);
    setErrorMessage(null);
    try {
      const resp = await fetch("/api/v1/admin/standalone/invitations", {
        method: "POST",
        credentials: "include",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ email, full_name: fullName, role_code: "employee" }),
      });
      if (!resp.ok) throw new Error("Gagal mengirim undangan.");
      setEmail("");
      setFullName("");
      setStatusMessage("Undangan terkirim.");
    } catch (err) {
      setErrorMessage(err instanceof Error ? err.message : "Gagal mengirim undangan.");
    }
  }

  async function addUnit() {
    setStatusMessage(null);
    setErrorMessage(null);
    try {
      const resp = await fetch("/api/v1/admin/standalone/units", {
        method: "POST",
        credentials: "include",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ unit_type: unitType, name: unitName }),
      });
      if (!resp.ok) throw new Error("Gagal menambahkan unit organisasi.");
      setUnitName("");
      setStatusMessage("Unit organisasi ditambahkan.");
    } catch (err) {
      setErrorMessage(err instanceof Error ? err.message : "Gagal menambahkan unit organisasi.");
    }
  }

  return (
    <div>
      <p>
        Mode 3 memungkinkan Daylog berjalan mandiri tanpa HRIS Nusawork. Kebijakan default Google
        Sign-In: <strong>Invitation-Only</strong>.
      </p>

      {statusMessage && <SuccessState message={statusMessage} />}
      {errorMessage && <ErrorState message={errorMessage} />}

      <div className="action-row">
        <button type="button" className="btn-primary" onClick={() => void enableStandaloneMode()}>
          Aktifkan Mode Standalone
        </button>
      </div>

      <h3>Undang Pegawai via Email</h3>
      <div className="form-group">
        <label htmlFor="invite-email">Email Undangan</label>
        <input
          id="invite-email"
          type="email"
          value={email}
          onChange={(e) => setEmail(e.target.value)}
          placeholder="pegawai@perusahaan.test"
        />
      </div>
      <div className="form-group">
        <label htmlFor="invite-name">Nama Lengkap</label>
        <input
          id="invite-name"
          type="text"
          value={fullName}
          onChange={(e) => setFullName(e.target.value)}
          placeholder="Nama pegawai"
        />
      </div>
      <button type="button" className="btn-secondary" onClick={() => void sendInvitation()}>
        Kirim Undangan
      </button>

      <h3>Struktur Organisasi Manual</h3>
      <div className="form-group">
        <label htmlFor="unit-type">Tipe Unit</label>
        <select
          id="unit-type"
          value={unitType}
          onChange={(e) => setUnitType(e.target.value as "branch" | "department" | "division")}
        >
          <option value="branch">Cabang</option>
          <option value="department">Departemen</option>
          <option value="division">Divisi</option>
        </select>
      </div>
      <div className="form-group">
        <label htmlFor="unit-name">Nama Unit Organisasi</label>
        <input
          id="unit-name"
          type="text"
          value={unitName}
          onChange={(e) => setUnitName(e.target.value)}
          placeholder="Kantor Pusat"
        />
      </div>
      <button type="button" className="btn-secondary" onClick={() => void addUnit()}>
        Tambah Unit
      </button>
    </div>
  );
}
