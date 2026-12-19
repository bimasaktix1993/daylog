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

  return (
    <div className="tiptap-toolbar" role="toolbar" aria-label="Pemformatan teks">
      <button
        type="button"
        className="btn-secondary"
        onClick={() => editor.chain().focus().toggleBold().run()}
      >
        Bold
      </button>
      <button
        type="button"
        className="btn-secondary"
        onClick={() => editor.chain().focus().toggleItalic().run()}
      >
        Italic
      </button>
      <button
        type="button"
        className="btn-secondary"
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
