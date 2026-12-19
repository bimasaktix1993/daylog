import { Navigate } from "react-router-dom";
import type { ReactNode } from "react";
import type { RoleCode } from "../api/schema";
import { useAuth } from "../auth/AuthContext";
import { ErrorState } from "./StateViews";

export function RoleGuard({
  children,
  allowedRoles,
}: {
  children: ReactNode;
  allowedRoles?: RoleCode[];
}) {
  const { user } = useAuth();

  if (!user) {
    return <Navigate to="/login" replace />;
  }

  if (allowedRoles && !allowedRoles.some((r) => user.roles.includes(r))) {
    return (
      <main className="page-container">
        <ErrorState
          title="Akses Ditolak (403)"
          message="Anda tidak memiliki izin mengakses halaman ini."
        />
      </main>
    );
  }

  return <>{children}</>;
}
