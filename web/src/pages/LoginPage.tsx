import { useState, type FormEvent } from "react";
import { useNavigate } from "react-router-dom";
import { loginWithNik, requestPasswordReset } from "../api/client";
import { useAuth } from "../auth/AuthContext";
import { ErrorState, LoadingState, SuccessState } from "../components/StateViews";

export function LoginPage() {
  const navigate = useNavigate();
  const { setUser } = useAuth();

  const [mode, setMode] = useState<"login" | "reset">("login");
  const [nik, setNik] = useState("");
  const [password, setPassword] = useState("");
  const [resetIdentifier, setResetIdentifier] = useState("");
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [success, setSuccess] = useState<string | null>(null);

  async function handleLogin(e: FormEvent) {
    e.preventDefault();
    setError(null);
    setSuccess(null);
    setLoading(true);
    try {
      const user = await loginWithNik(nik.trim(), password);
      setUser(user);
      navigate(user.onboarded ? "/today" : "/onboarding", { replace: true });
    } catch (err) {
      setError(err instanceof Error ? err.message : "Login gagal.");
    } finally {
      setLoading(false);
    }
  }

  async function handleReset(e: FormEvent) {
    e.preventDefault();
    setError(null);
    setSuccess(null);
    setLoading(true);
    try {
      const message = await requestPasswordReset(resetIdentifier.trim());
      setSuccess(message);
    } catch (err) {
      setError(err instanceof Error ? err.message : "Gagal mengirim permintaan reset.");
    } finally {
      setLoading(false);
    }
  }

  return (
    <main className="auth-page">
      <section className="auth-card" aria-labelledby="login-heading">
        <h1 id="login-heading">Masuk ke Daylog</h1>
        <p className="subtitle">Catatan kerja harian dan briefing tim yang aman.</p>

        {error && <ErrorState message={error} />}
        {success && <SuccessState message={success} />}
        {loading && <LoadingState message="Memproses..." />}

        {mode === "login" ? (
          <>
            <a href="/api/v1/auth/google/start" className="btn-google">
              Masuk dengan Google Workspace
            </a>

            <div className="divider" role="separator">
              <span>atau dengan NIK</span>
            </div>

            <form onSubmit={handleLogin} className="auth-form">
              <label htmlFor="nik-input">NIK</label>
              <input
                id="nik-input"
                type="text"
                required
                autoComplete="username"
                value={nik}
                onChange={(e) => setNik(e.target.value)}
              />

              <label htmlFor="password-input">Password</label>
              <input
                id="password-input"
                type="password"
                required
                autoComplete="current-password"
                value={password}
                onChange={(e) => setPassword(e.target.value)}
              />

              <button type="submit" className="btn-primary" disabled={loading}>
                Masuk
              </button>
            </form>

            <button
              type="button"
              className="btn-link"
              onClick={() => {
                setError(null);
                setSuccess(null);
                setMode("reset");
              }}
            >
              Lupa password?
            </button>
          </>
        ) : (
          <form onSubmit={handleReset} className="auth-form">
            <label htmlFor="reset-identifier">NIK atau Email Kerja</label>
            <input
              id="reset-identifier"
              type="text"
              required
              value={resetIdentifier}
              onChange={(e) => setResetIdentifier(e.target.value)}
            />
            <button type="submit" className="btn-primary" disabled={loading}>
              Kirim Tautan Reset
            </button>
            <button
              type="button"
              className="btn-link"
              onClick={() => {
                setError(null);
                setSuccess(null);
                setMode("login");
              }}
            >
              Kembali ke halaman login
            </button>
          </form>
        )}
      </section>
    </main>
  );
}
