/**
 * Generated OpenAPI TypeScript contract for Daylog backend (`utoipa`).
 * Regenerate from the backend OpenAPI spec with: `npm run gen:api`.
 */
export type RoleCode = "member" | "manager" | "viewer" | "admin";

export interface paths {
  "/api/v1/auth/login": {
    post: {
      requestBody: {
        content: {
          "application/json": {
            nik: string;
            password: string;
          };
        };
      };
      responses: {
        200: {
          content: {
            "application/json": {
              user: components["schemas"]["UserProfile"];
            };
          };
        };
        401: {
          content: {
            "application/json": components["schemas"]["ApiError"];
          };
        };
        403: {
          content: {
            "application/json": components["schemas"]["ApiError"];
          };
        };
      };
    };
  };
  "/api/v1/auth/password-reset/request": {
    post: {
      requestBody: {
        content: {
          "application/json": {
            identifier: string;
          };
        };
      };
      responses: {
        200: {
          content: {
            "application/json": {
              message: string;
            };
          };
        };
      };
    };
  };
  "/api/v1/auth/google/start": {
    get: {
      responses: {
        302: never;
      };
    };
  };
}

export interface components {
  schemas: {
    UserProfile: {
      id: string;
      employee_code: string;
      full_name: string;
      email: string;
      roles: RoleCode[];
      onboarded: boolean;
      timezone?: string;
    };
    ApiError: {
      code?: string;
      error: string;
    };
  };
}
