export interface SaveDiaryResult {
  kind: "saved" | "unauthorized" | "conflict" | "offline" | "error";
  version?: number;
  serverVersion?: number;
  serverContentHtml?: string;
  message?: string;
}

export interface ActivityItemDto {
  id: string;
  title: string;
  description?: string;
  source_name?: string;
  is_late?: boolean;
  is_hidden_by_user?: boolean;
  user_note?: string;
}

export interface SalesContextDto {
  leads: Array<{ id: string; name: string }>;
  activities: Array<{ id: string; summary: string }>;
  upcoming_plans: Array<{ id: string; date: string; title: string }>;
}

export interface AiWritingResponse {
  generation_id: string;
  label: string;
  auto_applied: boolean;
  content: string;
}

export async function saveDiaryDraft(params: {
  entryDate: string;
  contentHtml: string;
  expectedVersion: number;
}): Promise<SaveDiaryResult> {
  try {
    const res = await fetch(`/api/v1/diaries/${params.entryDate}`, {
      method: "PUT",
      headers: { "Content-Type": "application/json" },
      credentials: "include",
      body: JSON.stringify({
        content_html: params.contentHtml,
        expected_version: params.expectedVersion,
      }),
    });

    if (res.status === 401) {
      return { kind: "unauthorized" };
    }

    if (res.status === 409) {
      const body = (await res.json().catch(() => ({}))) as {
        server_version?: number;
        server_content_html?: string;
      };
      return {
        kind: "conflict",
        serverVersion: body.server_version ?? params.expectedVersion + 1,
        serverContentHtml: body.server_content_html ?? "",
      };
    }

    if (!res.ok) {
      return { kind: "error", message: `Gagal menyimpan draft (${res.status}).` };
    }

    const body = (await res.json().catch(() => ({}))) as { version?: number };
    return { kind: "saved", version: body.version ?? params.expectedVersion + 1 };
  } catch {
    return { kind: "offline" };
  }
}

export async function requestAiWriting(params: {
  action: "polish_notes" | "format_four_sections" | "draft_from_activities";
  entryDate: string;
  draftText: string;
}): Promise<
  | { kind: "ok"; data: AiWritingResponse }
  | { kind: "unavailable" }
  | { kind: "quota" }
  | { kind: "error"; message: string }
> {
  try {
    const res = await fetch("/api/v1/ai/writing", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      credentials: "include",
      body: JSON.stringify({
        action: params.action,
        entry_date: params.entryDate,
        draft_text: params.draftText,
      }),
    });

    if (res.status === 503) return { kind: "unavailable" };
    if (res.status === 429) return { kind: "quota" };
    if (!res.ok) return { kind: "error", message: `AI gagal (${res.status}).` };

    const data = (await res.json()) as AiWritingResponse;
    return { kind: "ok", data };
  } catch {
    return { kind: "unavailable" };
  }
}

export async function fetchActivityItems(entryDate: string): Promise<ActivityItemDto[]> {
  try {
    const res = await fetch(`/api/v1/integrations/activities?date=${entryDate}`, {
      credentials: "include",
    });
    if (!res.ok) return [];
    const data = (await res.json()) as { items?: ActivityItemDto[] };
    return data.items ?? [];
  } catch {
    return [];
  }
}

export async function fetchSalesContext(nik: string): Promise<SalesContextDto> {
  try {
    const res = await fetch(`/api/v1/integrations/context/sales/${encodeURIComponent(nik)}?days_ahead=7`, {
      credentials: "include",
    });
    if (!res.ok) return { leads: [], activities: [], upcoming_plans: [] };
    return (await res.json()) as SalesContextDto;
  } catch {
    return { leads: [], activities: [], upcoming_plans: [] };
  }
}
