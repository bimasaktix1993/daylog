import { useEffect, useState } from "react";
import { saveDiaryDraft } from "../api/diary";

export interface DiaryConflict {
  serverVersion: number;
  serverContentHtml: string;
}

interface UseAutosaveDiaryOptions {
  entryDate: string;
  content: string;
  version: number;
  onVersionUpdated: (nextVersion: number) => void;
  onPersistLocal: () => void;
  onClearLocal: () => void;
  intervalMs?: number;
}

export function useAutosaveDiary({
  entryDate,
  content,
  version,
  onVersionUpdated,
  onPersistLocal,
  onClearLocal,
  intervalMs = 30_000,
}: UseAutosaveDiaryOptions) {
  const [statusMessage, setStatusMessage] = useState<string | null>(null);
  const [offlineBanner, setOfflineBanner] = useState<boolean>(false);
  const [showReloginModal, setShowReloginModal] = useState(false);
  const [conflict, setConflict] = useState<DiaryConflict | null>(null);

  async function saveDraft() {
    setStatusMessage(null);
    onPersistLocal();

    const res = await saveDiaryDraft({
      entryDate,
      contentHtml: content,
      expectedVersion: version,
    });

    if (res.kind === "saved") {
      onVersionUpdated(res.version ?? version + 1);
      setOfflineBanner(false);
      onClearLocal();
      setStatusMessage("Draft tersimpan.");
    } else if (res.kind === "offline") {
      setOfflineBanner(true);
    } else if (res.kind === "unauthorized") {
      setShowReloginModal(true);
    } else if (res.kind === "conflict") {
      setConflict({
        serverVersion: res.serverVersion ?? version + 1,
        serverContentHtml: res.serverContentHtml ?? "",
      });
    } else {
      setStatusMessage(res.message ?? "Gagal menyimpan draft.");
    }
  }

  useEffect(() => {
    const id = window.setInterval(() => {
      if (content.trim().length > 0) {
        void saveDraft();
      }
    }, intervalMs);
    return () => window.clearInterval(id);
  });

  return {
    statusMessage,
    offlineBanner,
    showReloginModal,
    setShowReloginModal,
    conflict,
    setConflict,
    saveDraft,
  };
}
