import type { AiWritingResponse } from "../../api/diary";

interface AiAssistantDialogProps {
  aiPreview: AiWritingResponse;
  aiEditing: boolean;
  aiEditedText: string;
  onChangeEditedText: (text: string) => void;
  onStartEditing: () => void;
  onApply: () => void;
  onReject: () => void;
}

export function AiAssistantDialog({
  aiPreview,
  aiEditing,
  aiEditedText,
  onChangeEditedText,
  onStartEditing,
  onApply,
  onReject,
}: AiAssistantDialogProps) {
  return (
    <section className="ai-preview-box" aria-label="Preview AI Writing Assistant">
      <span className="ai-badge">{aiPreview.label}</span>
      {aiEditing ? (
        <textarea
          aria-label="Sunting hasil AI"
          className="diary-textarea"
          rows={5}
          value={aiEditedText}
          onChange={(e) => onChangeEditedText(e.target.value)}
        />
      ) : (
        <p>{aiPreview.content}</p>
      )}
      <div className="action-row">
        <button type="button" className="btn-primary" onClick={onApply}>
          Terapkan
        </button>
        <button type="button" className="btn-secondary" onClick={onStartEditing}>
          Sunting
        </button>
        <button type="button" className="btn-secondary" onClick={onReject}>
          Tolak
        </button>
      </div>
    </section>
  );
}
