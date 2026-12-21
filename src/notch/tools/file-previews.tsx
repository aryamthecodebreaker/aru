import { ArrowLeft, ArrowUp, File, FileSearch, Folder, Music, Film, Type, FileText } from "lucide-react";
import { useEffect, useMemo, useState } from "react";
import { useJsonSetting } from "../../lib/hooks";
import { Notice, Seg, Spinner } from "../../ui/controls";
import { baseName, errText, fmtSize, ft, PathPicker } from "./files/shared";
import { Details, FileActions, PreviewView, type Preview } from "./quick-look";
import type { ToolCtx, ToolDef } from "./types";

// Owner: thread "Build file tools". Native side: src-tauri/src/tools/file_previews.rs.
// Explorer and Finder add-ons, done inside Aru: nothing is installed into
// the shell, so there's nothing to break or uninstall.

type Card = { name: string; path: string; dir: boolean; size: number; modified_ms: number; kind: string; lang: string; ext: string };
type Gallery = { path: string; parent: string | null; cards: Card[]; total: number };
type Faces = { thumbs: Record<string, string>; snippets: Record<string, string> };
type Filter = "all" | "images" | "docs" | "code";

const PAGE = 60;
const FILTERS: Record<Filter, (c: Card) => boolean> = {
  all: () => true,
  images: (c) => c.dir || c.kind === "image" || c.kind === "svg",
  docs: (c) => c.dir || ["pdf", "markdown", "text", "csv", "json"].includes(c.kind),
  code: (c) => c.dir || c.kind === "code" || c.kind === "json",
};

function CardFace({ c, faces }: { c: Card; faces: Faces }) {
  const thumb = faces.thumbs[c.path];
  const snip = faces.snippets[c.path];
  if (c.dir) return <Folder className="fp-icon" />;
  if (thumb) return <img className="fp-thumb" src={thumb} alt="" loading="lazy" />;
  if (snip !== undefined && snip !== "") return <pre className="fp-snip">{snip}</pre>;
  const Icon = c.kind === "audio" ? Music : c.kind === "video" ? Film : c.kind === "font" ? Type : c.kind === "pdf" || c.kind === "markdown" ? FileText : File;
  return (
    <div className="fp-generic">
      <Icon className="fp-icon" />
      {c.ext && <span className="fp-ext">{c.ext}</span>}
    </div>
  );
}

function FilePreviews(_: ToolCtx) {
  const [folder, setFolder] = useJsonSetting<string>("tool.file-previews.folder", "");
  const [g, setG] = useState<Gallery | null>(null);
  const [faces, setFaces] = useState<Faces>({ thumbs: {}, snippets: {} });
  const [shown, setShown] = useState(PAGE);
  const [filter, setFilter] = useState<Filter>("all");
  const [open, setOpen] = useState<Preview | null>(null);
  const [homes, setHomes] = useState<[string, string][]>([]);
  const [err, setErr] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  useEffect(() => void ft<[string, string][]>("file-previews", "home").then(setHomes).catch(() => {}), []);
  useEffect(() => {
    if (!folder) return setG(null);
    let live = true;
    setBusy(true);
    setErr(null);
    setOpen(null);
    setShown(PAGE);
    setFaces({ thumbs: {}, snippets: {} });
    ft<Gallery>("file-previews", "gallery", { path: folder })
      .then((gallery) => {
        if (live) setG(gallery);
      })
      .catch((e) => {
        if (live) {
          setErr(errText(e));
          setG(null);
        }
      })
      .finally(() => {
        if (live) setBusy(false);
      });
    return () => {
      live = false;
    };
  }, [folder]);

  const cards = useMemo(() => (g?.cards ?? []).filter(FILTERS[filter]), [g, filter]);
  const visible = cards.slice(0, shown);

  // Thumbnails and first lines for the cards on screen, a page at a time.
  useEffect(() => {
    const need = visible.filter((c) => !c.dir && !(c.path in faces.thumbs) && !(c.path in faces.snippets)).map((c) => c.path);
    if (!need.length) return;
    let live = true;
    ft<Faces>("file-previews", "faces", { paths: need.slice(0, PAGE), size: 220 })
      .then((f) => {
        if (!live) return;
        // Mark the ones with no face so they aren't asked for again.
        const blank = Object.fromEntries(need.slice(0, PAGE).filter((p) => !(p in f.thumbs) && !(p in f.snippets)).map((p) => [p, ""]));
        setFaces((x) => ({ thumbs: { ...x.thumbs, ...f.thumbs }, snippets: { ...x.snippets, ...blank, ...f.snippets } }));
      })
      .catch(() => {});
    return () => {
      live = false;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [visible.length, g, filter]);

  const pick = async (c: Card) => {
    if (c.dir) return void setFolder(c.path);
    try {
      setOpen(await ft<Preview>("quick-look", "preview", { path: c.path }));
    } catch (e) {
      setErr(errText(e));
    }
  };

  if (open)
    return (
      <div className="ft ql">
        <div className="row ql-head">
          <button className="icon-btn" aria-label="Back to the folder" title="Back to the folder" onClick={() => setOpen(null)}>
            <ArrowLeft />
          </button>
          <div className="grow ft-holder-main">
            <strong className="truncate">{open.name}</strong>
            <Details p={open} />
          </div>
          <FileActions path={open.path} onErr={setErr} />
        </div>
        {err && <Notice>{err}</Notice>}
        <div className="ft-scroll">
          <PreviewView p={open} />
        </div>
      </div>
    );

  return (
    <div className="ft">
      <PathPicker paths={folder ? [folder] : []} onChange={(p) => void setFolder(p[0] ?? "")} single files={false} />
      <div className="row wrap">
        {g?.parent && (
          <button className="icon-btn" aria-label="Up one folder" title="Up one folder" onClick={() => void setFolder(g.parent!)}>
            <ArrowUp />
          </button>
        )}
        <strong className="truncate grow" title={folder}>
          {folder ? baseName(folder) : "Pick a folder"}
        </strong>
        {homes.map(([n, p]) => (
          <button key={p} className={`btn sm ghost ${p === folder ? "on" : ""}`} onClick={() => void setFolder(p)}>
            {n}
          </button>
        ))}
      </div>
      {g && <Seg label="Show" value={filter} onChange={setFilter} options={[{ value: "all", label: "Everything" }, { value: "images", label: "Images" }, { value: "docs", label: "Documents" }, { value: "code", label: "Code" }]} />}
      {err && <Notice>{err}</Notice>}
      {!folder ? (
        <div className="dropzone">
          <FileSearch width={26} height={26} />
          <p>See a folder as previews: photos and SVGs as thumbnails, and the first lines of text, code, Markdown and CSV files.</p>
          <p className="faint">Click a file for the full preview, including PDFs, video, audio and fonts.</p>
        </div>
      ) : busy ? (
        <Spinner />
      ) : (
        <div className="ft-scroll">
          <div className="fp-grid">
            {visible.map((c) => (
              <button key={c.path} className="fp-card" onClick={() => void pick(c)} title={c.name}>
                <div className="fp-face">
                  <CardFace c={c} faces={faces} />
                </div>
                <span className="truncate fp-name">{c.name}</span>
                <span className="faint fp-meta">{c.dir ? "Folder" : fmtSize(c.size)}</span>
              </button>
            ))}
          </div>
          {cards.length === 0 && <p className="muted">Nothing to show here.</p>}
          {cards.length > shown && (
            <button className="btn sm fp-more" onClick={() => setShown((s) => s + PAGE)}>
              Show {Math.min(PAGE, cards.length - shown)} more of {cards.length - shown}
            </button>
          )}
        </div>
      )}
    </div>
  );
}

export const tool: ToolDef = {
  id: "file-previews",
  name: "File previews",
  blurb: "See a folder as thumbnails and first lines, for more file types.",
  icon: FileSearch,
  platforms: ["windows", "mac", "linux"],
  status: "ready",
  words: ["browse folder thumbnails", "explorer add-ons", "preview pane", "thumbnails", "svg preview", "markdown preview", "gallery"],
  Comp: FilePreviews,
};
