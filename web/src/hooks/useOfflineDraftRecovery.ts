import { useState } from "react";
import { clearLocalDraft, loadLocalDraft, saveLocalDraft } from "../diary/draftStore";

export interface OfflineDraftState {
  entryDate: string;
  setEntryDate: (next: string) => void;
  currentDate: string;
  content: string;
  version: number;
  setVersion: (next: number) => void;
  updateContent: (next: string) => void;
  persistDraft: (overrideContent?: string, overrideVersion?: number) => void;
  clearDraft: () => void;
}

export function todayIso(): string {
  return new Date().toISOString().slice(0, 10);
}

export function useOfflineDraftRecovery(initialDate?: string): OfflineDraftState {
  const [currentDate] = useState<string>(() => initialDate ?? todayIso());
  const [entryDate, setEntryDate] = useState<string>(() => initialDate ?? todayIso());
  const [content, setContent] = useState<string>(
    () => loadLocalDraft(initialDate ?? todayIso())?.contentHtml ?? "",
  );
  const [version, setVersion] = useState<number>(
    () => loadLocalDraft(initialDate ?? todayIso())?.version ?? 1,
  );

  function updateContent(next: string) {
    setContent(next);
    saveLocalDraft(entryDate, next, version);
  }

  function persistDraft(overrideContent = content, overrideVersion = version) {
    saveLocalDraft(entryDate, overrideContent, overrideVersion);
  }

  function clearDraft() {
    clearLocalDraft(entryDate);
  }

  return {
    entryDate,
    setEntryDate,
    currentDate,
    content,
    version,
    setVersion,
    updateContent,
    persistDraft,
    clearDraft,
  };
}
