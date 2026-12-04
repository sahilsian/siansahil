import { useEffect, useRef, useState } from "react";
import { EditorContent, useEditor, useEditorState } from "@tiptap/react";
import StarterKit from "@tiptap/starter-kit";
import ImageExtension from "@tiptap/extension-image";
import { Bold, Heading2, Heading3, ImagePlus, Images, Italic, Link2, List, ListOrdered, Loader2, Redo2, Undo2 } from "lucide-react";
import { api, type Image } from "../api";
import { docToMarkdown, markdownToHtml, safeHref, safeImageSrc } from "../lib/markdown";
import { prepareImage, previewUrl } from "../lib/images";
import { LibraryDialog } from "./ImageLibrary";
import { errorMessage } from "./ui";

interface Props {
  value: string;
  onChange: (markdown: string) => void;
  placeholder?: string;
  id?: string;
  /** Turns on the image buttons: photos are uploaded to / picked from this site. */
  images?: { siteId: string; siteUrl: string | null };
}

/**
 * A block image. `url` is the address stored in the markdown (often a site path like
 * "/media/x.jpg"); `src` is where the dashboard loads it from for the preview.
 */
const RichImage = ImageExtension.extend({
  addAttributes() {
    return {
      ...this.parent?.(),
      url: {
        default: null,
        parseHTML: (el) => el.getAttribute("data-url"),
        renderHTML: (attrs) => (attrs.url ? { "data-url": attrs.url } : {}),
      },
    };
  },
}).configure({ inline: false, allowBase64: false });

/** WYSIWYG editor that reads and writes the websites' markdown subset. */
export function RichTextEditor({ value, onChange, id, images }: Props) {
  // Remember what we last emitted, so outside changes (e.g. "Discard") reload the
  // editor but our own edits don't reset the cursor.
  const lastEmitted = useRef(value);
  const siteUrl = images?.siteUrl ?? null;
  const toHtml = (markdown: string) => markdownToHtml(markdown, (src) => previewUrl(src, siteUrl));
  const fileInput = useRef<HTMLInputElement>(null);
  const [uploading, setUploading] = useState(false);
  const [libraryOpen, setLibraryOpen] = useState(false);
  const [imageError, setImageError] = useState<string | null>(null);

  const editor = useEditor({
    extensions: [
      RichImage,
      StarterKit.configure({
        blockquote: false,
        code: false,
        codeBlock: false,
        horizontalRule: false,
        strike: false,
        underline: false,
        heading: { levels: [1, 2, 3] },
        link: {
          openOnClick: false,
          autolink: true,
          defaultProtocol: "https",
          protocols: ["http", "https", "mailto", "tel"],
          isAllowedUri: (url) => safeHref(url) !== null,
        },
      }),
    ],
    content: toHtml(value),
    editorProps: {
      attributes: {
        class: "prose-editor",
        ...(id ? { id } : {}),
        role: "textbox",
        "aria-multiline": "true",
      },
    },
    onUpdate: ({ editor }) => {
      const markdown = docToMarkdown(editor.getJSON());
      lastEmitted.current = markdown;
      onChange(markdown);
    },
  });

  useEffect(() => {
    if (editor && value !== lastEmitted.current) {
      lastEmitted.current = value;
      editor.commands.setContent(toHtml(value), { emitUpdate: false });
    }
  }, [editor, value]);

  const state = useEditorState({
    editor,
    selector: ({ editor }) =>
      editor
        ? {
            bold: editor.isActive("bold"),
            italic: editor.isActive("italic"),
            link: editor.isActive("link"),
            h2: editor.isActive("heading", { level: 2 }),
            h3: editor.isActive("heading", { level: 3 }),
            bullet: editor.isActive("bulletList"),
            ordered: editor.isActive("orderedList"),
            canUndo: editor.can().undo(),
            canRedo: editor.can().redo(),
          }
        : null,
  });

  if (!editor || !state) return null;

  const setLink = () => {
    const previous = String(editor.getAttributes("link").href ?? "");
    const input = window.prompt("Link address (e.g. https://example.com or /contact). Leave empty to remove the link.", previous);
    if (input === null) return;
    if (input.trim() === "") {
      editor.chain().focus().extendMarkRange("link").unsetLink().run();
      return;
    }
    const href = safeHref(input.includes(":") || input.startsWith("/") ? input : `https://${input}`);
    if (!href) {
      window.alert("That link address isn't allowed. Use a web address, an email (mailto:) or a page path like /contact.");
      return;
    }
    editor.chain().focus().extendMarkRange("link").setLink({ href }).run();
  };

  /** Put photos into the text at the cursor, each on its own line. */
  const insertImages = (picked: Image[]) => {
    const nodes = picked.flatMap((image) => {
      const url = safeImageSrc(image.url);
      return url ? [{ type: "image", attrs: { src: previewUrl(url, siteUrl), url, alt: image.alternativeText ?? "" } }] : [];
    });
    if (nodes.length) editor.chain().focus().insertContent(nodes).run();
  };

  const uploadImages = async (files: FileList | null) => {
    if (!images || !files?.length) return;
    setImageError(null);
    setUploading(true);
    try {
      for (const file of Array.from(files)) {
        const { blob, name } = await prepareImage(file);
        insertImages([await api.uploadImage(images.siteId, blob, name)]);
      }
    } catch (e) {
      setImageError(errorMessage(e));
    } finally {
      setUploading(false);
      if (fileInput.current) fileInput.current.value = "";
    }
  };

  const tools = [
    { label: "Bold", icon: Bold, active: state.bold, run: () => editor.chain().focus().toggleBold().run() },
    { label: "Italic", icon: Italic, active: state.italic, run: () => editor.chain().focus().toggleItalic().run() },
    { label: "Link", icon: Link2, active: state.link, run: setLink },
    { label: "Heading", icon: Heading2, active: state.h2, run: () => editor.chain().focus().toggleHeading({ level: 2 }).run() },
    { label: "Subheading", icon: Heading3, active: state.h3, run: () => editor.chain().focus().toggleHeading({ level: 3 }).run() },
    { label: "Bulleted list", icon: List, active: state.bullet, run: () => editor.chain().focus().toggleBulletList().run() },
    { label: "Numbered list", icon: ListOrdered, active: state.ordered, run: () => editor.chain().focus().toggleOrderedList().run() },
  ];

  return (
    <div className="rounded-lg border border-stone-300 bg-white focus-within:border-stone-500 focus-within:ring-2 focus-within:ring-stone-200">
      <div className="flex flex-wrap items-center gap-0.5 border-b border-stone-200 p-1" role="toolbar" aria-label="Formatting">
        {tools.map(({ label, icon: Icon, active, run }) => (
          <button
            key={label}
            type="button"
            title={label}
            aria-label={label}
            aria-pressed={active}
            onClick={run}
            className={`rounded-md p-2 ${active ? "bg-stone-900 text-white" : "text-stone-700 hover:bg-stone-100"}`}
          >
            <Icon size={18} />
          </button>
        ))}
        {images && (
          <>
            <span className="mx-1 h-6 w-px bg-stone-200" />
            <button
              type="button"
              title="Upload image"
              aria-label="Upload image"
              disabled={uploading}
              onClick={() => fileInput.current?.click()}
              className="rounded-md p-2 text-stone-700 hover:bg-stone-100 disabled:opacity-50"
            >
              {uploading ? <Loader2 size={18} className="animate-spin" /> : <ImagePlus size={18} />}
            </button>
            <button
              type="button"
              title="Choose an uploaded image"
              aria-label="Choose an uploaded image"
              onClick={() => setLibraryOpen(true)}
              className="rounded-md p-2 text-stone-700 hover:bg-stone-100"
            >
              <Images size={18} />
            </button>
            <input
              ref={fileInput}
              type="file"
              accept="image/jpeg,image/png,image/webp,image/heic,image/heif"
              multiple
              hidden
              onChange={(e) => uploadImages(e.target.files)}
            />
          </>
        )}
        <span className="mx-1 h-6 w-px bg-stone-200" />
        <button
          type="button"
          title="Undo"
          aria-label="Undo"
          disabled={!state.canUndo}
          onClick={() => editor.chain().focus().undo().run()}
          className="rounded-md p-2 text-stone-700 hover:bg-stone-100 disabled:opacity-30"
        >
          <Undo2 size={18} />
        </button>
        <button
          type="button"
          title="Redo"
          aria-label="Redo"
          disabled={!state.canRedo}
          onClick={() => editor.chain().focus().redo().run()}
          className="rounded-md p-2 text-stone-700 hover:bg-stone-100 disabled:opacity-30"
        >
          <Redo2 size={18} />
        </button>
      </div>
      <EditorContent editor={editor} />
      {imageError && (
        <p role="alert" className="border-t border-stone-200 px-3 py-2 text-sm text-red-700">
          {imageError}
        </p>
      )}
      {images && libraryOpen && (
        <LibraryDialog
          siteId={images.siteId}
          siteUrl={images.siteUrl}
          current={[]}
          onClose={() => setLibraryOpen(false)}
          onPick={(picked) => {
            setLibraryOpen(false);
            insertImages(picked);
          }}
        />
      )}
    </div>
  );
}
