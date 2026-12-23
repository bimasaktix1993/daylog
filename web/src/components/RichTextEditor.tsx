import { EditorContent, useEditor } from "@tiptap/react";
import StarterKit from "@tiptap/starter-kit";

export function RichTextToolbar({
  content,
  onApplyHtml,
}: {
  content: string;
  onApplyHtml: (html: string) => void;
}) {
  const editor = useEditor({
    extensions: [StarterKit],
    content,
    onUpdate: ({ editor: e }) => {
      onApplyHtml(e.getHTML());
    },
  });

  if (!editor) return null;

  const isBold = editor.isActive("bold");
  const isItalic = editor.isActive("italic");
  const isBulletList = editor.isActive("bulletList");

  return (
    <div
      className="tiptap-toolbar flex flex-wrap items-center gap-2 rounded-lg border border-slate-200 bg-slate-50 p-2"
      role="toolbar"
      aria-label="Pemformatan teks"
    >
      <button
        type="button"
        aria-pressed={isBold}
        className={isBold ? "btn-primary text-xs font-semibold" : "btn-secondary text-xs"}
        onClick={() => editor.chain().focus().toggleBold().run()}
      >
        Bold
      </button>
      <button
        type="button"
        aria-pressed={isItalic}
        className={isItalic ? "btn-primary text-xs italic" : "btn-secondary text-xs"}
        onClick={() => editor.chain().focus().toggleItalic().run()}
      >
        Italic
      </button>
      <button
        type="button"
        aria-pressed={isBulletList}
        className={isBulletList ? "btn-primary text-xs" : "btn-secondary text-xs"}
        onClick={() => editor.chain().focus().toggleBulletList().run()}
      >
        List
      </button>
      <div className="tiptap-surface" aria-hidden="true">
        <EditorContent editor={editor} />
      </div>
    </div>
  );
}
