import { plural } from "../../lib/format";
import { ArrowLeft, Check, ChevronLeft, ChevronRight, Code2, Copy, Eye, ExternalLink, File, Folder, FolderOpen } from "../../ui/icons";
import { useEffect, useMemo, useRef, useState } from "react";
import { api } from "../../lib/api";
import { FILE_MANAGER } from "../../lib/platform";
import { createSession } from "../../lib/store";
import { Notice, Spinner } from "../../ui/controls";
import { later } from "../../ui/later";
import { baseName, errText, fmtDate, fmtSize, ft, PathPicker, PickArea } from "./files/shared";
import type { ToolCtx, ToolDef } from "./types";

// Owner: thread "Build file tools". Native side: src-tauri/src/tools/quick_look.rs.

export type Entry = { name: string; path: string; dir: boolean; size: number; modified_ms: number };
export type Preview = {
  path: string;
  name: string;
  kind: string;
  mime: string;
  lang: string;
  size: number;
  modified_ms: number;
  created_ms: number;
  readonly: boolean;
  hidden: boolean;
  text: string | null;
  truncated: boolean;
  data: string | null;
  width: number | null;
  height: number | null;
  rows: string[][] | null;
  more_rows: boolean;
  entries: Entry[] | null;
  item_count: number | null;
  hex: string | null;
  note: string | null;
};

const KIND_NAME: Record<string, string> = {
  image: "Image",
  svg: "SVG image",
  pdf: "PDF",
  video: "Video",
  audio: "Audio",
  markdown: "Markdown",
  code: "Code",
  text: "Text",
  json: "JSON",
  csv: "Table",
  font: "Font",
  folder: "Folder",
  binary: "File",
};

function b64ToBlobUrl(b64: string, mime: string): string | null {
  let bin: string;
  try {
    bin = atob(b64);
  } catch {
    return null; // malformed base64: show nothing instead of crashing the render
  }
  const bytes = new Uint8Array(bin.length);
  for (let i = 0; i < bin.length; i++) bytes[i] = bin.charCodeAt(i);
  return URL.createObjectURL(new Blob([bytes], { type: mime }));
}

function useBlobUrl(b64: string | null, mime: string) {
  const url = useMemo(() => (b64 ? b64ToBlobUrl(b64, mime) : null), [b64, mime]);
  useEffect(() => () => void (url && URL.revokeObjectURL(url)), [url]);
  return url;
}

function FontSample({ p }: { p: Preview }) {
  const [family, setFamily] = useState<string | null>(null);
  const [err, setErr] = useState<string | null>(null);
  useEffect(() => {
    if (!p.data) return;
    let live = true;
    const fam = `aru-peek-${Math.random().toString(36).slice(2)}`;
    let face: FontFace;
    try {
      const bin = atob(p.data);
      const bytes = new Uint8Array(bin.length);
      for (let i = 0; i < bin.length; i++) bytes[i] = bin.charCodeAt(i);
      face = new FontFace(fam, bytes);
    } catch {
      setErr("This font couldn't be read.");
      return;
    }
    face
      .load()
      .then((f) => {
        if (!live) return;
        document.fonts.add(f);
        setFamily(fam);
      })
      .catch(() => {
        if (live) setErr("This font couldn't be read.");
      });
    return () => {
      live = false;
      void document.fonts.delete(face);
    };
  }, [p.data]);
  if (err) return <Notice>{err}</Notice>;
  if (!family) return <Spinner />;
  return (
    <div className="ql-font" style={{ fontFamily: family }}>
      <p style={{ fontSize: 34 }}>Aa Bb Cc 123</p>
      <p style={{ fontSize: 20 }}>The quick brown fox jumps over the lazy dog.</p>
      <p style={{ fontSize: 14 }}>ABCDEFGHIJKLMNOPQRSTUVWXYZ abcdefghijklmnopqrstuvwxyz 0123456789 !?&amp;@#</p>
    </div>
  );
}

export const LINE_LIMIT = 6000;

/** The first LINE_LIMIT lines of `text`, and how many lines it has in all.
 *  The line break that ends a file doesn't start another line. */
export function capLines(text: string): { shown: string[]; total: number } {
  const lines = text.split(/\r?\n/);
  return { shown: lines.slice(0, LINE_LIMIT), total: lines.length - (lines[lines.length - 1] ? 0 : 1) };
}

/** `truncated`: `text` is only the start of the file, so its line count isn't the file's. */
function Lines({ text, truncated }: { text: string; truncated: boolean }) {
  const { shown, total } = useMemo(() => capLines(text), [text]);
  return (
    <>
      <pre className="ql-code">
        {shown.map((l, i) => (
          <div key={i}>
            <span className="ql-ln">{i + 1}</span>
            <span>{l || " "}</span>
          </div>
        ))}
      </pre>
      {total > shown.length ? (
        <p className="faint">
          Showing the first {LINE_LIMIT.toLocaleString("en-US")}
          {truncated ? "" : ` of ${total.toLocaleString("en-US")}`} lines. Open the file to see the rest.
        </p>
      ) : (
        truncated && <p className="faint">Showing the first 512 KB.</p>
      )}
    </>
  );
}

const Markdown = later(() => import("./files/markdown").then((m) => m.Markdown));

/** The preview itself, also used by File previews. */
export function PreviewView({ p, open }: { p: Preview; open?: (path: string) => void }) {
  const [source, setSource] = useState(false);
  const blobMime = p.kind === "pdf" || p.kind === "video" || p.kind === "audio" ? p.mime : "";
  const blob = useBlobUrl(blobMime ? p.data : null, blobMime);
  // Not every computer can play every format (MP4 on Linux, for one).
  const [silent, setSilent] = useState<string | null>(null);
  const cantPlay = () => setSilent(blob);
  useEffect(() => setSource(false), [p.path]);

  if (p.note) return <Notice info>{p.note}</Notice>;
  if (blob && silent === blob) return <Notice info>Aru can't play this one here. Open it to play it in its own app.</Notice>;
  // Says itself what it left out.
  const lines = <Lines text={p.text ?? ""} truncated={p.truncated} />;
  let body: React.ReactNode = null;
  switch (p.kind) {
    case "image":
      body = p.data && <img className="ql-img" src={`data:${p.mime};base64,${p.data}`} alt={p.name} />;
      break;
    case "svg":
      body = source ? lines : <img className="ql-img ql-checker" src={`data:image/svg+xml;charset=utf-8,${encodeURIComponent(p.text ?? "")}`} alt={p.name} />;
      break;
    case "pdf":
      body = blob && <iframe className="ql-frame" src={blob} title={p.name} />;
      break;
    case "video":
      body = blob && <video className="ql-img" src={blob} controls onError={cantPlay} />;
      break;
    case "audio":
      body = blob && <audio src={blob} controls className="ql-audio" onError={cantPlay} />;
      break;
    case "font":
      body = <FontSample p={p} />;
      break;
    case "markdown":
      body = source ? lines : <Markdown key={p.path} text={p.text ?? ""} />;
      break;
    case "csv":
      body = (
        <div className="ql-table-wrap">
          <table className="ql-table">
            <tbody>
              {(p.rows ?? []).map((r, i) => (
                <tr key={i}>
                  {r.map((c, j) => (i === 0 ? <th key={j}>{c}</th> : <td key={j}>{c}</td>))}
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      );
      break;
    case "folder":
      body = (
        <ul className="list ql-entries">
          {(p.entries ?? []).map((e) => (
            <li key={e.path}>
              <button className="ql-entry" onClick={() => open?.(e.path)} disabled={!open}>
                {e.dir ? <Folder width={15} /> : <File width={15} />}
                <span className="truncate grow">{e.name}</span>
                <span className="faint">{e.dir ? "" : fmtSize(e.size)}</span>
              </button>
            </li>
          ))}
          {(p.item_count ?? 0) > (p.entries?.length ?? 0) && <li className="faint">…and {(p.item_count ?? 0) - (p.entries?.length ?? 0)} more</li>}
        </ul>
      );
      break;
    case "binary":
      body = (
        <>
          <p className="faint">No preview for this kind of file. The first bytes:</p>
          <pre className="ql-code ql-hex">{p.hex}</pre>
        </>
      );
      break;
    default:
      body = lines;
  }
  return (
    <div className="ql-body">
      {(p.kind === "svg" || p.kind === "markdown") && (
        <button className="btn sm ghost ql-source" onClick={() => setSource((s) => !s)}>
          <Code2 /> {source ? "Preview" : "Source"}
        </button>
      )}
      {body}
      {p.more_rows ? <p className="faint">Showing the first {p.rows?.length} rows. There are more.</p> : p.truncated && body !== lines && <p className="faint">Showing the first 512 KB.</p>}
    </div>
  );
}

export function Details({ p }: { p: Preview }) {
  const bits = [
    KIND_NAME[p.kind] ?? "File",
    p.kind === "folder" ? `${plural(p.item_count ?? 0, "item")} · ${fmtSize(p.size)} in files here` : fmtSize(p.size),
    p.width && p.height ? `${p.width} × ${p.height}` : null,
    `Modified ${fmtDate(p.modified_ms)}`,
    p.readonly ? "Read-only" : null,
    p.hidden ? "Hidden" : null,
  ].filter(Boolean);
  return <div className="faint ql-details">{bits.join(" · ")}</div>;
}

/** Previous and next file in the folder, with the buttons or ← and →. */
export function Stepper({ files, path, onStep }: { files: string[]; path: string; onStep: (path: string) => void }) {
  const at = files.indexOf(path);
  const step = (by: number) => {
    const next = files[at + by];
    if (at >= 0 && next) onStep(next);
  };
  const latest = useRef(step);
  latest.current = step;
  useEffect(() => {
    const key = (e: globalThis.KeyboardEvent) => {
      // Text boxes and players use these keys themselves.
      if (e.ctrlKey || e.altKey || e.metaKey || (e.target instanceof Element && e.target.closest("input, textarea, select, audio, video"))) return;
      if (e.key === "ArrowRight") latest.current(1);
      else if (e.key === "ArrowLeft") latest.current(-1);
    };
    window.addEventListener("keydown", key);
    return () => window.removeEventListener("keydown", key);
  }, []);
  if (at < 0 || files.length < 2) return null;
  return (
    <span className="ql-step">
      <button className="icon-btn" aria-label="Previous file" title="Previous (←)" disabled={at === 0} onClick={() => step(-1)}>
        <ChevronLeft />
      </button>
      <span className="faint num">
        {at + 1} of {files.length}
      </span>
      <button className="icon-btn" aria-label="Next file" title="Next (→)" disabled={at === files.length - 1} onClick={() => step(1)}>
        <ChevronRight />
      </button>
    </span>
  );
}

export function FileActions({ path, onErr }: { path: string; onErr: (e: string) => void }) {
  const [copied, setCopied] = useState(false);
  useEffect(() => {
    if (!copied) return;
    const t = window.setTimeout(() => setCopied(false), 1500);
    return () => window.clearTimeout(t);
  }, [copied]);
  return (
    <>
      <button className="btn sm" onClick={() => api.fileOpen(path).catch((e) => onErr(errText(e)))}>
        <ExternalLink /> Open
      </button>
      <button className="icon-btn" aria-label={`Show in ${FILE_MANAGER}`} title={`Show in ${FILE_MANAGER}`} onClick={() => api.showInFolder(path).catch((e) => onErr(errText(e)))}>
        <FolderOpen />
      </button>
      <button className="icon-btn" aria-label="Copy path" title={copied ? "Copied" : "Copy path"} onClick={() => api.clipCopy(path).then(() => setCopied(true), (e) => onErr(errText(e)))}>
        {copied ? <Check /> : <Copy />}
      </button>
    </>
  );
}

/** What's open, under it the folders it was opened from. `files`: the
 *  folder's files, to step through. */
type Look = { path: string; files: string[] };
const useStack = createSession<Look[]>([]);

function QuickLook(_: ToolCtx) {
  const [stack, setStack] = useStack();
  const [last, setP] = useState<Preview | null>(null);
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState<string | null>(null);
  const top = stack[stack.length - 1] as Look | undefined;
  const cur = top?.path;
  // Never the file before this one, beside buttons that act on this one.
  const p = last?.path === cur ? last : null;

  useEffect(() => {
    if (!cur) return setP(null);
    let live = true;
    setBusy(true);
    setErr(null);
    ft<Preview>("quick-look", "preview", { path: cur })
      .then((x) => live && setP(x))
      .catch((e) => live && (setErr(errText(e)), setP(null)))
      .finally(() => live && setBusy(false));
    return () => {
      live = false;
    };
  }, [cur]);

  return (
    <div className="ft ql">
      <PathPicker paths={cur ? [cur] : []} onChange={(ps) => setStack(ps.slice(0, 1).map((path) => ({ path, files: [] })))} single label="Pick a file" />
      {cur && (
        <div className="row ql-head">
          {stack.length > 1 && (
            <button className="icon-btn" aria-label="Back to the folder" title="Back to the folder" onClick={() => setStack(stack.slice(0, -1))}>
              <ArrowLeft />
            </button>
          )}
          <div className="grow ft-holder-main">
            <strong className="truncate" title={cur}>
              {p?.name ?? baseName(cur)}
            </strong>
            {p && <Details p={p} />}
          </div>
          {busy && <Spinner size={14} />}
          {top && <Stepper files={top.files} path={top.path} onStep={(path) => setStack([...stack.slice(0, -1), { ...top, path }])} />}
          <FileActions path={cur} onErr={setErr} />
        </div>
      )}
      {err && <Notice>{err}</Notice>}
      {!cur ? (
        <PickArea
          icon={Eye}
          single
          paths={[]}
          onChange={(ps) => setStack(ps.map((path) => ({ path, files: [] })))}
          title="Click to pick a file, or drop one on the notch."
          hint="Photos, PDFs, videos, code, Markdown, CSV tables, fonts and folders. Nothing is changed."
        />
      ) : (
        p && (
          <div className="ft-scroll">
            <PreviewView p={p} open={(path) => setStack([...stack, { path, files: (p.entries ?? []).filter((e) => !e.dir).map((e) => e.path) }])} />
          </div>
        )
      )}
    </div>
  );
}

export const tool: ToolDef = {
  id: "quick-look",
  name: "Quick look",
  blurb: "Preview files without an app.",
  icon: Eye,
  group: "Files",
  platforms: ["windows", "mac", "linux"],
  status: "ready",
  takesFiles: true,
  words: ["preview a file", "peek", "preview", "view file", "open pdf", "see image"],
  Comp: QuickLook,
};
