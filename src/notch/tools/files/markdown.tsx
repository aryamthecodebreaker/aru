import { openUrl } from "@tauri-apps/plugin-opener";
import { useMemo } from "react";
import { renderNote } from "../../../lib/note";

/** A Markdown file, read-only. On its own because the Markdown reader and the
 *  HTML cleaner behind it are big, and few people open one. */
export function Markdown({ text }: { text: string }) {
  const html = useMemo(() => renderNote(text), [text]);
  return (
    <div
      className="ql-md note-read"
      dangerouslySetInnerHTML={{ __html: html }}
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
