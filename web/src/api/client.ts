import type { components } from "./schema";

export type UserProfile = components["schemas"]["UserProfile"];
export type ApiErrorBody = components["schemas"]["ApiError"];

export class ApiError extends Error {
  status: number;
  code?: string;

  constructor(status: number, message: string, code?: string) {
    super(message);
    this.status = status;
    this.code = code;
  }
}

export async function loginWithNik(nik: string, password: string): Promise<UserProfile> {
  const res = await fetch("/api/v1/auth/login", {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    credentials: "include",
    body: JSON.stringify({ nik, password }),
  });

  const data = (await res.json().catch(() => ({}))) as {
    user?: UserProfile;
    error?: string;
    code?: string;
  };

  if (!res.ok) {
    const message =
      data.code === "account_inactive"
        ? "Akun Anda sudah tidak aktif. Hubungi Administrator."
        : (data.error ?? "Login gagal. Periksa NIK dan password Anda.");
    throw new ApiError(res.status, message, data.code);
  }

  if (!data.user) {
    throw new ApiError(500, "Respons server tidak lengkap.");
  }

  return data.user;
}

export async function requestPasswordReset(identifier: string): Promise<string> {
  const res = await fetch("/api/v1/auth/password-reset/request", {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({ identifier }),
  });

  const data = (await res.json().catch(() => ({}))) as {
    message?: string;
    error?: string;
  };

  if (!res.ok) {
    throw new ApiError(res.status, data.error ?? "Gagal mengirim permintaan reset password.");
  }

  return data.message ?? "Tautan reset password telah dikirim jika akun terdaftar.";
}
