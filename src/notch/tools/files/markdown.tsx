import { openUrl } from "@tauri-apps/plugin-opener";
import { NoteRead } from "../../../ui/NoteRead";

/** A Markdown file, read-only. On its own because the Markdown reader and the
 *  HTML cleaner behind it are big, and few people open one. */
export function Markdown({ text }: { text: string }) {
  return (
    <NoteRead
      className="ql-md note-read"
      text={text}
      onClick={(e) => {
        // A link must never load inside the notch: it would replace it.
        const a = (e.target as HTMLElement).closest("a");
        if (!a) return;
        e.preventDefault();
        const href = a.getAttribute("href") ?? "";
        if (/^(https?:|mailto:)/i.test(href)) void openUrl(href);
      }}
    />
  );
}
