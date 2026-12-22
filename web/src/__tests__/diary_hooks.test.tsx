import { act, renderHook } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { saveDiaryDraft } from "../api/diary";
import { loadLocalDraft, saveLocalDraft } from "../diary/draftStore";
import { useAutosaveDiary } from "../hooks/useAutosaveDiary";
import { useOfflineDraftRecovery } from "../hooks/useOfflineDraftRecovery";

vi.mock("../api/diary", () => ({
  saveDiaryDraft: vi.fn(),
}));

describe("useOfflineDraftRecovery", () => {
  beforeEach(() => {
    window.localStorage.clear();
  });

  it("restores an existing draft from localStorage and persists updates", () => {
    saveLocalDraft("2026-12-22", "<p>draft awal</p>", 3);
    const { result } = renderHook(() => useOfflineDraftRecovery("2026-12-22"));

    expect(result.current.content).toBe("<p>draft awal</p>");
    expect(result.current.version).toBe(3);

    act(() => {
      result.current.updateContent("<p>draft diperbarui</p>");
    });
    expect(loadLocalDraft("2026-12-22")?.contentHtml).toBe("<p>draft diperbarui</p>");

    act(() => {
      result.current.clearDraft();
    });
    expect(loadLocalDraft("2026-12-22")).toBeNull();
  });
});

describe("useAutosaveDiary", () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it("updates version and clears local draft on successful save", async () => {
    vi.mocked(saveDiaryDraft).mockResolvedValueOnce({ kind: "saved", version: 2 });
    const onVersionUpdated = vi.fn();
    const onPersistLocal = vi.fn();
    const onClearLocal = vi.fn();

    const { result } = renderHook(() =>
      useAutosaveDiary({
        entryDate: "2026-12-22",
        content: "<p>hello</p>",
        version: 1,
        onVersionUpdated,
        onPersistLocal,
        onClearLocal,
        intervalMs: 60_000,
      }),
    );

    await act(async () => {
      await result.current.saveDraft();
    });

    expect(onPersistLocal).toHaveBeenCalledTimes(1);
    expect(onVersionUpdated).toHaveBeenCalledWith(2);
    expect(onClearLocal).toHaveBeenCalledTimes(1);
    expect(result.current.statusMessage).toBe("Draft tersimpan.");
    expect(result.current.offlineBanner).toBe(false);
  });

  it("shows offline banner when save returns offline", async () => {
    vi.mocked(saveDiaryDraft).mockResolvedValueOnce({ kind: "offline" });
    const { result } = renderHook(() =>
      useAutosaveDiary({
        entryDate: "2026-12-22",
        content: "<p>offline</p>",
        version: 1,
        onVersionUpdated: vi.fn(),
        onPersistLocal: vi.fn(),
        onClearLocal: vi.fn(),
        intervalMs: 60_000,
      }),
    );

    await act(async () => {
      await result.current.saveDraft();
    });

    expect(result.current.offlineBanner).toBe(true);
  });

  it("captures conflict payload on 409 response", async () => {
    vi.mocked(saveDiaryDraft).mockResolvedValueOnce({
      kind: "conflict",
      serverVersion: 5,
      serverContentHtml: "<p>server</p>",
    });
    const { result } = renderHook(() =>
      useAutosaveDiary({
        entryDate: "2026-12-22",
        content: "<p>local</p>",
        version: 4,
        onVersionUpdated: vi.fn(),
        onPersistLocal: vi.fn(),
        onClearLocal: vi.fn(),
        intervalMs: 60_000,
      }),
    );

    await act(async () => {
      await result.current.saveDraft();
    });

    expect(result.current.conflict).toEqual({
      serverVersion: 5,
      serverContentHtml: "<p>server</p>",
    });
  });
});
