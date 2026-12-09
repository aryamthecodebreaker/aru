import DOMPurify from "dompurify";
import { marked } from "marked";

/** Markdown to HTML for read mode. Notes can come from anywhere (synced
 *  vaults, downloads), so raw HTML in them is sanitized: no scripts, event
 *  handlers, iframes, forms or styles that could reach Aru's IPC. */
export function renderNote(md: string): string {
  const raw = marked.parse(md, { async: false }) as string;
  return DOMPurify.sanitize(raw, {
    USE_PROFILES: { html: true },
    FORBID_TAGS: ["style", "form", "button", "textarea", "select", "iframe", "object", "embed"],
    FORBID_ATTR: ["style"],
  });
}
