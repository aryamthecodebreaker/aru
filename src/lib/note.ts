import DOMPurify from "dompurify";
import { Marked } from "marked";

const escapeHtml = (s: string) => s.replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]!);

/** Where a link to another note points, inside the rendered page. */
const NOTE_HREF = "#note=";

const md = new Marked({
  extensions: [
    {
      // Obsidian's links: [[Note]], [[Folder/Note#Heading]], [[Note|shown text]],
      // and ![[file]] for something embedded.
      name: "wikilink",
      level: "inline",
      start: (src) => src.search(/!?\[\[/),
      tokenizer(src) {
        const m = /^!?\[\[([^[\]|\n]+)(?:\|([^[\]\n]+))?\]\]/.exec(src);
        return m ? { type: "wikilink", raw: m[0], to: m[1].trim(), shown: (m[2] ?? m[1]).trim() } : undefined;
      },
      renderer: (t) => `<a href="${NOTE_HREF}${encodeURIComponent(t.to)}">${escapeHtml(t.shown)}</a>`,
    },
  ],
});

/** The block of properties some apps keep at the top of a note. */
const FRONT_MATTER = /^---\r?\n(?:[\s\S]*?\r?\n)?---[ \t]*(?:\r?\n|$)/;

/** A web picture's address over https: Aru loads none over plain http. */
const overHttps = (url: string) => url.replace(/^[\x00-\x20]*(?:http:[\\/]*|[\\/]{2,})/i, "https://");

/** The same for a srcset, read a word at a time: an address may hold commas,
 *  and a comma ends it only before a space or after a size. */
function srcsetOverHttps(srcset: string): string {
  let address = true;
  return srcset.replace(/\S+/g, (word) => {
    const from = address ? 0 : word.indexOf(",");
    if (from < 0) return word;
    const url = word.slice(from).replace(/^,+/, "");
    address = !url || url.endsWith(",");
    return word.slice(0, word.length - url.length) + overHttps(url);
  });
}

/** Markdown to HTML for read mode. Notes can come from anywhere (synced
 *  vaults, downloads), so raw HTML in them is sanitized: no scripts, event
 *  handlers, iframes, forms or styles that could reach Aru's IPC.
 *  `tasks`: tick boxes can be clicked (they come out disabled otherwise). */
export function renderNote(text: string, tasks = false, showImages = false): string {
  return notePreview(text, tasks, showImages).html;
}

export function notePreview(text: string, tasks: boolean, showImages: boolean) {
  const raw = md.parse(text.replace(FRONT_MATTER, ""), { async: false }) as string;
  // Template contents belong to an inert document, including during cleanup.
  const template = document.createElement("template");
  template.innerHTML = raw;
  const root = template.content.ownerDocument.createElement("div");
  root.append(template.content);
  DOMPurify.sanitize(root, {
    IN_PLACE: true,
    USE_PROFILES: { html: true },
    FORBID_TAGS: ["style", "form", "button", "textarea", "select", "iframe", "object", "embed"],
    FORBID_ATTR: tasks ? ["style", "disabled"] : ["style"],
  });

  let hidden = false;
  for (const el of root.querySelectorAll("[src], [srcset], [poster], [background]")) {
    for (const attr of ["src", "srcset", "poster", "background"]) {
      if (showImages) {
        const value = el.getAttribute(attr);
        if (value) el.setAttribute(attr, attr === "srcset" ? srcsetOverHttps(value) : overHttps(value));
      } else {
        const value = el.getAttribute(attr)?.replace(/[\t\n\r]/g, "").replace(/^[\x00-\x20]+/, "");
        if (!value) continue;
        const web = attr === "srcset" ? /(?:^|,)[\s\x00-\x20]*(?:https?:|[\\/]{2})/i : /^\s*(?:https?:|[\\/]{2})/i;
        if (!web.test(value)) continue;
        el.removeAttribute(attr);
        if (el.matches("img, picture source, input[type=image]") || attr === "background" || attr === "poster") hidden = true;
      }
    }
  }
  return { html: root.innerHTML, hidden };
}

/** The note a link in the page points at, or null for any other link:
 *  "[[Note#Heading]]" and "[text](Folder/Note.md)" both give a note's name. */
export function linkedNote(href: string): string | null {
  const wiki = href.startsWith(NOTE_HREF);
  // In a web address "#" and "?" end the path; one that belongs to the name is written %23 or %3F.
  const path = wiki ? href.slice(NOTE_HREF.length) : href.replace(/[?#].*$/, "");
  if (!wiki && (/^[a-z][a-z0-9+.-]*:|^[#/]/i.test(href) || !/\.md$/i.test(path))) return null;
  try {
    const name = decodeURIComponent(path);
    return (wiki ? name.replace(/#.*$/, "") : name).replace(/^\.\//, "").replace(/\.md$/i, "").trim() || null;
  } catch {
    return null;
  }
}

/** `name` as seen from the folder of the note `from`, or null when it leaves the vault. */
function beside(from: string, name: string): string | null {
  const at = from.split("/").slice(0, -1);
  for (const part of name.split("/")) {
    if (part === "..") {
      if (at.pop() === undefined) return null;
    } else if (part && part !== ".") at.push(part);
  }
  return at.join("/");
}

/** The file a linked name means: that path, or a note of that name anywhere
 *  in the vault (the one nearest the top), as Obsidian looks it up. Capitals
 *  as written win, since "foo.md" and "Foo.md" can be two notes.
 *  `from`: the note holding the link, when its path starts there, as in
 *  "[text](../Note.md)". */
export function findNote(files: string[], name: string, from?: string): string | null {
  const near = from === undefined ? null : beside(from, name);
  const named = name.replace(/^(?:\.{1,2}\/)+/, "");
  const exact = (want: string) => files.find((f) => f === want) ?? files.find((f) => f.toLowerCase() === want.toLowerCase());
  const hit = near && exact(`${near}.md`);
  if (hit) return hit;
  const want = `${named}.md`;
  const low = want.toLowerCase();
  const hits = files.filter((f) => f.toLowerCase() === low || f.toLowerCase().endsWith(`/${low}`));
  const other = (f: string) => (f === want || f.endsWith(`/${want}`) ? 0 : 1);
  return hits.sort((a, b) => other(a) - other(b) || a.split("/").length - b.split("/").length)[0] ?? null;
}

/** A link written with a path, as "[text](../Note.md)", starts at its own note; "[[Note]]" doesn't. */
export const isPathLink = (href: string) => !href.startsWith(NOTE_HREF);

/** The note with its nth tick box (as rendered, from 0) switched. */
export function toggleTask(text: string, n: number): string {
  const front = FRONT_MATTER.exec(text)?.[0] ?? "";
  let fence = "";
  let quoted = 0;
  let seen = -1;
  const lines = text.slice(front.length).split("\n");
  for (const [i, line] of lines.entries()) {
    const depth = /^\s*(?:>\s*)*/.exec(line)![0].split(">").length - 1;
    // A code sample ends with its quote, and a deeper "> ```" is part of the sample.
    if (depth < quoted) fence = "";
    if (!fence) quoted = 0;
    const f = /^\s*(?:>\s*)*(`{3,}|~{3,})/.exec(line)?.[1];
    if (f && !fence) [fence, quoted] = [f, depth];
    else if (f && depth === quoted && f[0] === fence[0] && f.length >= fence.length) fence = "";
    if (f || fence) continue;
    const box = /^(\s*(?:>\s*)*(?:[-*+]|\d+[.)])\s+\[)([ xX])(\]\s)/.exec(line);
    if (!box || ++seen !== n) continue;
    lines[i] = box[1] + (box[2] === " " ? "x" : " ") + line.slice(box[1].length + 1);
    return front + lines.join("\n");
  }
  return text;
}
