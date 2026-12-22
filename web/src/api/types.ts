export type RoleCode = "member" | "manager" | "viewer" | "admin";

export interface UserProfile {
  id: string;
  employee_code: string;
  full_name: string;
  email: string;
  roles: RoleCode[];
  onboarded: boolean;
  timezone?: string;
}

export interface ApiErrorBody {
  code?: string;
  error: string;
}
