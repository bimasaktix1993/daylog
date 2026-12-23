import { useQuery, useQueryClient } from "@tanstack/react-query";
import { useMemo, useState, type FormEvent } from "react";
import {
  fetchActivityItems,
  fetchSalesContext,
  requestAiWriting,
  type AiWritingResponse,
  type SalesContextDto,
} from "../api/diary";
import { loginWithNik } from "../api/client";
import { queryKeys } from "../api/queryClient";
import { EnsureQueryProvider } from "../api/QueryProvider";
import { useAuth } from "../auth/AuthContext";
import { ActivitySidebar } from "../components/diary/ActivitySidebar";
import { AiAssistantDialog } from "../components/diary/AiAssistantDialog";
import { SalesContextPanel } from "../components/diary/SalesContextPanel";
import { RichTextToolbar } from "../components/RichTextEditor";
import { ErrorState, SuccessState } from "../components/StateViews";
import { VoiceRecorderPanel } from "../components/VoiceRecorderPanel";
import { useAutosaveDiary } from "../hooks/useAutosaveDiary";
import { useOfflineDraftRecovery } from "../hooks/useOfflineDraftRecovery";

const TEMPLATES: Record<string, string> = {
  Umum: "Selesai:\n- \n\nSedang Dikerjakan:\n- \n\nRencana:\n- \n\nKendala:\n- ",
  Engineering: "Selesai:\n- PR/Issue:\n\nSedang Dikerjakan:\n- \n\nRencana:\n- \n\nKendala:\n- ",
  Sales: "Prospek Dihubungi:\n- \n\nFollow-up:\n- \n\nRencana 7 Hari:\n- \n\nKendala:\n- ",
};

const EMPTY_SALES_CONTEXT: SalesContextDto = {
  leads: [],
  activities: [],
  upcoming_plans: [],
};

function TodayDiaryPageContent() {
  const { user, setUser } = useAuth();
  const queryClient = useQueryClient();
  const draft = useOfflineDraftRecovery();
  const autosave = useAutosaveDiary({
    entryDate: draft.entryDate,
    content: draft.content,
    version: draft.version,
    onVersionUpdated: draft.setVersion,
    onPersistLocal: draft.persistDraft,
    onClearLocal: draft.clearDraft,
  });

  const [templateName, setTemplateName] = useState("Bebas");
  const [reloginNik, setReloginNik] = useState(user?.employee_code ?? "");
  const [reloginPassword, setReloginPassword] = useState("");
  const [reloginError, setReloginError] = useState<string | null>(null);
  const [hiddenActivityIds, setHiddenActivityIds] = useState<string[]>([]);
  const [tags, setTags] = useState<string[]>([]);
  const [tagInput, setTagInput] = useState("");
  const [comments, setComments] = useState<Array<{ id: string; text: string }>>([]);
  const [commentInput, setCommentInput] = useState("");
  const [reactionCount, setReactionCount] = useState(0);
  const [aiPreview, setAiPreview] = useState<AiWritingResponse | null>(null);
  const [aiError, setAiError] = useState<string | null>(null);
  const [aiEditing, setAiEditing] = useState(false);
  const [aiEditedText, setAiEditedText] = useState("");

  const activitiesQuery = useQuery({
    queryKey: queryKeys.diaryActivities(draft.entryDate),
    queryFn: () => fetchActivityItems(draft.entryDate),
  });

  const employeeCode = user?.employee_code ?? "";
  const salesContextQuery = useQuery({
    queryKey: queryKeys.salesContext(employeeCode),
    queryFn: () => fetchSalesContext(employeeCode),
    enabled: Boolean(employeeCode),
  });

  const activities = useMemo(
    () =>
      (activitiesQuery.data ?? []).map((item) =>
        hiddenActivityIds.includes(item.id)
          ? { ...item, is_hidden_by_user: true }
          : item,
      ),
    [activitiesQuery.data, hiddenActivityIds],
  );

  const salesContext = salesContextQuery.data ?? EMPTY_SALES_CONTEXT;

  async function handleSaveDraft() {
    await autosave.saveDraft();
    void queryClient.invalidateQueries({ queryKey: ["comparator"] });
    void queryClient.invalidateQueries({ queryKey: ["dashboard"] });
  }

  async function handleRelogin(e: FormEvent) {
    e.preventDefault();
    setReloginError(null);
    try {
      setUser(await loginWithNik(reloginNik.trim(), reloginPassword));
      autosave.setShowReloginModal(false);
      setReloginPassword("");
      await handleSaveDraft();
    } catch (err) {
      setReloginError(err instanceof Error ? err.message : "Login ulang gagal.");
    }
  }

  async function handleAiAction(action: "polish_notes" | "format_four_sections" | "draft_from_activities") {
    setAiError(null);
    setAiPreview(null);
    setAiEditing(false);
    const res = await requestAiWriting({ action, entryDate: draft.entryDate, draftText: draft.content });
    if (res.kind === "ok") {
      setAiPreview(res.data);
      setAiEditedText(res.data.content);
    } else if (res.kind === "unavailable") {
      setAiError("Layanan AI sedang tidak tersedia. Anda tetap dapat menulis secara manual.");
    } else if (res.kind === "quota") {
      setAiError("Kuota penggunaan AI hari ini telah tercapai.");
    } else {
      setAiError(res.message);
    }
  }

  function applyTemplate(name: string) {
    setTemplateName(name);
    if (TEMPLATES[name]) draft.updateContent(TEMPLATES[name]);
  }

  return (
    <section className="page-container diary-grid">
      <div className="diary-main">
        <h1>Daylog Hari Ini</h1>
        <p className="subtitle">Tanggal entri: {draft.entryDate}</p>

        {draft.entryDate < draft.currentDate && (
          <div role="status" className="state-box state-loading">
            Hari telah berganti. Anda masih mengedit diary tanggal {draft.entryDate}.{" "}
            <button type="button" className="btn-secondary" onClick={() => draft.setEntryDate(draft.currentDate)}>
              Pindah ke Hari Ini
            </button>
          </div>
        )}

        {autosave.offlineBanner && (
          <div role="alert" className="state-box state-warning">
            Koneksi terputus. Perubahan disimpan sementara di perangkat ini.
          </div>
        )}
        {autosave.statusMessage && <SuccessState message={autosave.statusMessage} />}

        <div className="template-row">
          <label htmlFor="template-select">Template Departemen</label>
          <select id="template-select" value={templateName} onChange={(e) => applyTemplate(e.target.value)}>
            <option value="Bebas">Mode Bebas</option>
            <option value="Umum">Umum (4 Bagian)</option>
            <option value="Engineering">Engineering</option>
            <option value="Sales">Sales</option>
          </select>
        </div>

        <RichTextToolbar content={draft.content} onApplyHtml={draft.updateContent} />
        <label htmlFor="diary-textarea">Isi Diary</label>
        <textarea
          id="diary-textarea"
          className="diary-textarea"
          rows={10}
          value={draft.content}
          onChange={(e) => draft.updateContent(e.target.value)}
          placeholder="Tulis progres hari ini (gunakan @nama untuk mention)..."
        />

        <div className="action-row">
          <button type="button" className="btn-primary" onClick={() => void handleSaveDraft()}>Simpan Draft</button>
          <button type="button" className="btn-secondary" onClick={() => void handleAiAction("polish_notes")}>Rapikan dengan AI</button>
          <button type="button" className="btn-secondary" onClick={() => void handleAiAction("format_four_sections")}>Format 4 Bagian</button>
          <button type="button" className="btn-secondary" onClick={() => void handleAiAction("draft_from_activities")}>Buat Draft dari Aktivitas</button>
        </div>

        <VoiceRecorderPanel onApplyTranscript={(t) => draft.updateContent(draft.content ? `${draft.content}\n${t}` : t)} />
        {aiError && <ErrorState message={aiError} />}
        {aiPreview && (
          <AiAssistantDialog
            aiPreview={aiPreview}
            aiEditing={aiEditing}
            aiEditedText={aiEditedText}
            onChangeEditedText={setAiEditedText}
            onStartEditing={() => setAiEditing(true)}
            onApply={() => { draft.updateContent(aiEditing ? aiEditedText : aiPreview.content); setAiPreview(null); setAiEditing(false); }}
            onReject={() => { setAiPreview(null); setAiEditing(false); }}
          />
        )}

        <section className="collab-section" aria-label="Kolaborasi Diary">
          <h2>Tag, Komentar &amp; Reaksi</h2>
          <div className="action-row">
            <input aria-label="Tambah tag" value={tagInput} onChange={(e) => setTagInput(e.target.value)} placeholder="Tambah tag..." />
            <button type="button" className="btn-secondary" onClick={() => { if (tagInput.trim()) { setTags((p) => [...p, tagInput.trim()]); setTagInput(""); } }}>Tambah Tag</button>
            <button type="button" className="btn-secondary" onClick={() => setReactionCount((c) => c + 1)}>Apresiasi ({reactionCount})</button>
          </div>
          {tags.length > 0 && <p>Tag: {tags.join(", ")}</p>}
          <div className="action-row">
            <input aria-label="Tulis komentar" value={commentInput} onChange={(e) => setCommentInput(e.target.value)} placeholder="Tulis komentar atau @mention..." />
            <button type="button" className="btn-secondary" onClick={() => { if (commentInput.trim()) { setComments((p) => [...p, { id: String(Date.now()), text: commentInput.trim() }]); setCommentInput(""); } }}>Kirim Komentar</button>
          </div>
          {comments.map((c) => <p key={c.id}>{c.text}</p>)}
        </section>
      </div>

      <aside className="diary-sidebar">
        <ActivitySidebar
          activities={activities}
          onPullActivity={(title) => draft.updateContent(`${draft.content}\n- ${title}`.trim())}
          onHideActivity={(id) => setHiddenActivityIds((prev) => (prev.includes(id) ? prev : [...prev, id]))}
        />
        <SalesContextPanel salesContext={salesContext} />
      </aside>

      {autosave.showReloginModal && (
        <div role="dialog" aria-label="Sesi Berakhir" className="modal-backdrop">
          <div className="card">
            <h2>Sesi Berakhir</h2>
            <p>Sesi Anda berakhir. Masuk kembali untuk menyimpan draft lokal Anda.</p>
            {reloginError && <ErrorState message={reloginError} />}
            <form onSubmit={handleRelogin} className="auth-form">
              <label htmlFor="relogin-nik">NIK</label>
              <input id="relogin-nik" value={reloginNik} onChange={(e) => setReloginNik(e.target.value)} required />
              <label htmlFor="relogin-password">Password</label>
              <input id="relogin-password" type="password" value={reloginPassword} onChange={(e) => setReloginPassword(e.target.value)} required />
              <button type="submit" className="btn-primary">Masuk Kembali</button>
            </form>
          </div>
        </div>
      )}

      {autosave.conflict && (
        <div role="dialog" aria-label="Konflik Versi" className="modal-backdrop">
          <div className="card">
            <h2>Konflik Versi</h2>
            <p>Daylog diperbarui dari perangkat lain. Bandingkan versi sebelum menyimpan.</p>
            <div><strong>Versi Server (v{autosave.conflict.serverVersion}):</strong><p>{autosave.conflict.serverContentHtml}</p></div>
            <div><strong>Draft Lokal Anda (v{draft.version}):</strong><p>{draft.content}</p></div>
            <div className="action-row">
              <button type="button" className="btn-secondary" onClick={() => { draft.setVersion(autosave.conflict!.serverVersion); draft.updateContent(autosave.conflict!.serverContentHtml); autosave.setConflict(null); }}>Gunakan Versi Server</button>
              <button type="button" className="btn-primary" onClick={() => { draft.setVersion(autosave.conflict!.serverVersion); autosave.setConflict(null); }}>Timpa dengan Draft Saya</button>
            </div>
          </div>
        </div>
      )}
    </section>
  );
}

export function TodayDiaryPage() {
  return (
    <EnsureQueryProvider>
      <TodayDiaryPageContent />
    </EnsureQueryProvider>
  );
}
