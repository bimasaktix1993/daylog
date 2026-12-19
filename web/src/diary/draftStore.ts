export interface LocalDraft {
  entryDate: string;
  contentHtml: string;
  version: number;
  updatedAt: string;
}

const KEY_PREFIX = "daylog:draft:";

export function saveLocalDraft(entryDate: string, contentHtml: string, version: number): LocalDraft {
  const draft: LocalDraft = {
    entryDate,
    contentHtml,
    version,
    updatedAt: new Date().toISOString(),
  };
  try {
    window.localStorage.setItem(`${KEY_PREFIX}${entryDate}`, JSON.stringify(draft));
  } catch {
    // Ignore storage quota errors gracefully
  }
  return draft;
}

export function loadLocalDraft(entryDate: string): LocalDraft | null {
  try {
    const raw = window.localStorage.getItem(`${KEY_PREFIX}${entryDate}`);
    if (!raw) return null;
    return JSON.parse(raw) as LocalDraft;
  } catch {
    return null;
  }
}

export function clearLocalDraft(entryDate: string): void {
  try {
    window.localStorage.removeItem(`${KEY_PREFIX}${entryDate}`);
  } catch {
    // Ignore storage errors
  }
}
