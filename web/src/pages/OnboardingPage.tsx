import { useState, type FormEvent } from "react";
import { useNavigate } from "react-router-dom";
import { useAuth } from "../auth/AuthContext";
import { SuccessState } from "../components/StateViews";

export function OnboardingPage() {
  const { user, setUser } = useAuth();
  const navigate = useNavigate();
  const [timezone, setTimezone] = useState(user?.timezone ?? "Asia/Jakarta");
  const [dailyReminder, setDailyReminder] = useState(true);
  const [saved, setSaved] = useState(false);

  function handleSubmit(e: FormEvent) {
    e.preventDefault();
    if (user) {
      setUser({ ...user, timezone, onboarded: true });
    }
    setSaved(true);
    navigate("/today", { replace: true });
  }

  return (
    <main className="page-container">
      <section className="card" aria-labelledby="onboarding-heading">
        <h1 id="onboarding-heading">Selamat Datang di Daylog</h1>
        <p>Lengkapi preferensi awal sebelum mulai menulis diary harian Anda.</p>

        {saved && <SuccessState message="Preferensi berhasil disimpan." />}

        <form onSubmit={handleSubmit} className="auth-form">
          <label htmlFor="tz-select">Zona Waktu Kerja</label>
          <select
            id="tz-select"
            value={timezone}
            onChange={(e) => setTimezone(e.target.value)}
          >
            <option value="Asia/Jakarta">WIB (Asia/Jakarta)</option>
            <option value="Asia/Makassar">WITA (Asia/Makassar)</option>
            <option value="Asia/Jayapura">WIT (Asia/Jayapura)</option>
          </select>

          <label className="checkbox-row">
            <input
              type="checkbox"
              checked={dailyReminder}
              onChange={(e) => setDailyReminder(e.target.checked)}
            />
            <span>Aktifkan pengingat harian di jam kerja</span>
          </label>

          <button type="submit" className="btn-primary">
            Selesai &amp; Mulai Daylog
          </button>
        </form>
      </section>
    </main>
  );
}
