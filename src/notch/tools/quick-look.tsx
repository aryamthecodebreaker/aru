import { ArrowLeft, Code2, Copy, Eye, ExternalLink, File, Folder, FolderOpen } from "lucide-react";
import { useEffect, useMemo, useState } from "react";
import { api } from "../../lib/api";
import { renderNote } from "../../lib/note";
import { FILE_MANAGER } from "../../lib/platform";
import { Notice, Spinner } from "../../ui/controls";
import { baseName, errText, fmtDate, fmtSize, ft, PathPicker } from "./files/shared";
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

function Lines({ text }: { text: string }) {
  const lines = useMemo(() => text.split(/\r?\n/), [text]);
  return (
    <pre className="ql-code">
      {lines.slice(0, 6000).map((l, i) => (
        <div key={i}>
          <span className="ql-ln">{i + 1}</span>
          <span>{l || " "}</span>
        </div>
      ))}
    </pre>
  );
}

/** The preview itself, also used by File previews. */
export function PreviewView({ p, open }: { p: Preview; open?: (path: string) => void }) {
  const [source, setSource] = useState(false);
  const blobMime = p.kind === "pdf" || p.kind === "video" || p.kind === "audio" ? p.mime : "";
  const blob = useBlobUrl(blobMime ? p.data : null, blobMime);
  const md = useMemo(() => (p.kind === "markdown" && p.text ? renderNote(p.text) : ""), [p.kind, p.text]);
  useEffect(() => setSource(false), [p.path]);

  if (p.note) return <Notice info>{p.note}</Notice>;
  let body: React.ReactNode = null;
  switch (p.kind) {
    case "image":
      body = p.data && <img className="ql-img" src={`data:${p.mime};base64,${p.data}`} alt={p.name} />;
      break;
    case "svg":
      body = source ? <Lines text={p.text ?? ""} /> : <img className="ql-img ql-checker" src={`data:image/svg+xml;charset=utf-8,${encodeURIComponent(p.text ?? "")}`} alt={p.name} />;
      break;
    case "pdf":
      body = blob && <iframe className="ql-frame" src={blob} title={p.name} />;
      break;
    case "video":
      body = blob && <video className="ql-img" src={blob} controls />;
      break;
    case "audio":
      body = blob && <audio src={blob} controls className="ql-audio" />;
      break;
    case "font":
      body = <FontSample p={p} />;
      break;
    case "markdown":
      body = source ? <Lines text={p.text ?? ""} /> : <div className="ql-md note-read" dangerouslySetInnerHTML={{ __html: md }} />;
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
      body = <Lines text={p.text ?? ""} />;
  }
  return (
    <div className="ql-body">
      {(p.kind === "svg" || p.kind === "markdown") && (
        <button className="btn sm ghost ql-source" onClick={() => setSource((s) => !s)}>
          <Code2 /> {source ? "Preview" : "Source"}
        </button>
      )}
      {body}
      {p.truncated && <p className="faint">Showing the first 512 KB.</p>}
    </div>
  );
}

export function Details({ p }: { p: Preview }) {
  const bits = [
    KIND_NAME[p.kind] ?? "File",
    p.kind === "folder" ? `${p.item_count ?? 0} items · ${fmtSize(p.size)} in files here` : fmtSize(p.size),
    p.width && p.height ? `${p.width} × ${p.height}` : null,
    `Modified ${fmtDate(p.modified_ms)}`,
    p.readonly ? "Read-only" : null,
    p.hidden ? "Hidden" : null,
  ].filter(Boolean);
  return <div className="faint ql-details">{bits.join(" · ")}</div>;
}

export function FileActions({ path, onErr }: { path: string; onErr: (e: string) => void }) {
  return (
    <>
      <button className="btn sm" onClick={() => api.fileOpen(path).catch((e) => onErr(errText(e)))}>
        <ExternalLink /> Open
      </button>
      <button className="icon-btn" aria-label={`Show in ${FILE_MANAGER}`} title={`Show in ${FILE_MANAGER}`} onClick={() => api.showInFolder(path).catch((e) => onErr(errText(e)))}>
        <FolderOpen />
      </button>
      <button className="icon-btn" aria-label="Copy path" title="Copy path" onClick={() => void api.clipCopy(path)}>
        <Copy />
      </button>
    </>
  );
}

function QuickLook(_: ToolCtx) {
  const [stack, setStack] = useState<string[]>([]);
  const [p, setP] = useState<Preview | null>(null);
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState<string | null>(null);
  const cur = stack[stack.length - 1];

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
      <PathPicker paths={cur ? [cur] : []} onChange={(ps) => setStack(ps.slice(0, 1))} single label="Pick a file" />
      {cur && (
        <div className="row ql-head">
          {stack.length > 1 && (
            <button className="icon-btn" aria-label="Back" title="Back" onClick={() => setStack((s) => s.slice(0, -1))}>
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
          <FileActions path={cur} onErr={setErr} />
        </div>
      )}
      {err && <Notice>{err}</Notice>}
      {!cur ? (
        <div className="dropzone">
          <Eye width={26} height={26} />
          <p>Pick any file to see it here: photos, PDFs, videos, code, Markdown, spreadsheets (CSV), fonts and folders.</p>
          <p className="faint">Nothing opens in another app, and nothing is changed.</p>
        </div>
      ) : (
        p && (
          <div className="ft-scroll">
            <PreviewView p={p} open={(path) => setStack((s) => [...s, path])} />
          </div>
        )
      )}
    </div>
  );
}

export const tool: ToolDef = {
  id: "quick-look",
  name: "Quick look",
  blurb: "Preview any file without opening an app.",
  icon: Eye,
  platforms: ["windows", "mac", "linux"],
  status: "ready",
  words: ["preview a file", "peek", "preview", "view file", "open pdf", "see image"],
  Comp: QuickLook,
};
