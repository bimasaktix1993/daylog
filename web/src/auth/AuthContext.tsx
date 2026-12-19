import { createContext, useContext, useState, type ReactNode } from "react";
import type { RoleCode } from "../api/schema";
import type { UserProfile } from "../api/client";

export type AuthUser = UserProfile;

interface AuthContextValue {
  user: AuthUser | null;
  setUser: (user: AuthUser | null) => void;
  hasRole: (role: RoleCode) => boolean;
  logout: () => void;
}

const AuthContext = createContext<AuthContextValue | null>(null);

export function AuthProvider({
  children,
  initialUser = null,
}: {
  children: ReactNode;
  initialUser?: AuthUser | null;
}) {
  const [user, setUser] = useState<AuthUser | null>(initialUser);

  const hasRole = (role: RoleCode) => Boolean(user?.roles.includes(role));
  const logout = () => setUser(null);

  return (
    <AuthContext.Provider value={{ user, setUser, hasRole, logout }}>
      {children}
    </AuthContext.Provider>
  );
}

export function useAuth(): AuthContextValue {
  const ctx = useContext(AuthContext);
  if (!ctx) {
    throw new Error("useAuth must be used inside AuthProvider");
  }
  return ctx;
}
