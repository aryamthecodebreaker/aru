import { ArrowLeft, ArrowUp, File, FolderOpen, FileSearch, Folder, Music, Film, Type, FileText } from "../../ui/icons";
import { useEffect, useMemo, useRef, useState } from "react";
import { useAsync, useJsonSetting } from "../../lib/hooks";
import { Notice, Seg, Spinner } from "../../ui/controls";
import { inBatches, lanes } from "./files/batches";
import { baseName, errText, fmtSize, ft, pickFiles } from "./files/shared";
import { Details, FileActions, PreviewView, Stepper, type Preview } from "./quick-look";
import type { ToolCtx, ToolDef } from "./types";

// Owner: thread "Build file tools". Native side: src-tauri/src/tools/file_previews.rs.
// Explorer and Finder add-ons, done inside Aru: nothing is installed into
// the shell, so there's nothing to break or uninstall.

type Card = { name: string; path: string; dir: boolean; size: number; modified_ms: number; kind: string; lang: string; ext: string };
type Gallery = { path: string; parent: string | null; cards: Card[]; total: number };
type Faces = { thumbs: Record<string, string>; snippets: Record<string, string>; later?: string[] };
type Filter = "all" | "images" | "docs" | "code";

const PAGE = 60;
/** The most entries the Rust side lists (file_previews.rs). */
const MOST = 2000;
const FILTER_NAME: Record<Filter, string> = { all: "Everything", images: "Images", docs: "Documents", code: "Code" };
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
  const [faces, setFaces] = useState<Faces>({ thumbs: {}, snippets: {} });
  const [shown, setShown] = useState(PAGE);
  const [filter, setFilter] = useState<Filter>("all");
  const [open, setOpen] = useState<Preview | null>(null);
  const [homes, setHomes] = useState<[string, string][]>([]);
  const [localErr, setLocalErr] = useState<string | null>(null);
  const grid = useRef<HTMLDivElement>(null);
  /** Pictures that have yet to be unpacked, or have only the camera's small one so far. */
  const later = useRef(new Set<string>());

  useEffect(() => void ft<[string, string][]>("file-previews", "home").then(setHomes).catch(() => {}), []);
  const gallery = useAsync(() => (folder ? ft<Gallery>("file-previews", "gallery", { path: folder }) : Promise.resolve(null)), [folder]);
  useEffect(() => {
    setOpen(null);
    setShown(PAGE);
    setFaces({ thumbs: {}, snippets: {} });
    later.current.clear();
    setLocalErr(null);
  }, [folder]);
  const g = folder ? (gallery.data ?? null) : null;
  const busy = folder && gallery.loading;
  const err = localErr ?? (folder && !gallery.loading ? gallery.error : null);

  const cards = useMemo(() => (g?.cards ?? []).filter(FILTERS[filter]), [g, filter]);
  // How many files each filter would leave (folders always show).
  const counts = useMemo(() => {
    const all = (g?.cards ?? []).filter((c) => !c.dir);
    return Object.fromEntries((Object.keys(FILTERS) as Filter[]).map((f) => [f, all.filter(FILTERS[f]).length])) as Record<Filter, number>;
  }, [g]);
  const visible = cards.slice(0, shown);

  // Thumbnails and first lines for the cards on screen, a few at a time: first
  // what is quick to get, then the pictures that have to be unpacked.
  useEffect(() => {
    if (!g || g.path !== folder) return;
    const paths = visible.filter((c) => !c.dir).map((c) => c.path);
    const need = paths.filter((p) => !(p in faces.thumbs) && !(p in faces.snippets) && !later.current.has(p));
    let live = true;
    const get = async (batch: string[], quick?: [number, number]) => {
      const f = await ft<Faces>("file-previews", "faces", { paths: batch, size: 220, quick });
      if (!live) return;
      for (const p of batch) later.current.delete(p);
      for (const p of f.later ?? []) later.current.add(p);
      // Mark the ones with no face so they aren't asked for again.
      const blank = Object.fromEntries(batch.filter((p) => !(p in f.thumbs) && !(p in f.snippets) && !later.current.has(p)).map((p) => [p, ""]));
      setFaces((x) => ({ thumbs: { ...x.thumbs, ...f.thumbs }, snippets: { ...x.snippets, ...blank, ...f.snippets } }));
    };
    void (async () => {
      const box = grid.current?.querySelector(".fp-face")?.getBoundingClientRect();
      const px = (n: number) => Math.round(n * window.devicePixelRatio);
      await inBatches(need, 6, lanes(4), () => live, (b) => get(b, [px(box?.width ?? 130), px(box?.height ?? 96)]));
      // Two at once at most: a photo takes some 40 MB while it is unpacked.
      await inBatches(paths.filter((p) => later.current.has(p)), 1, lanes(2), () => live, (b) => get(b));
    })();
    return () => {
      live = false;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [visible.length, g, filter, folder]);

  const files = useMemo(() => cards.filter((c) => !c.dir).map((c) => c.path), [cards]);
  // Stepping fast: only the last file asked for may open.
  const asked = useRef("");
  const look = async (path: string) => {
    asked.current = path;
    setLocalErr(null);
    try {
      const p = await ft<Preview>("quick-look", "preview", { path });
      if (asked.current === path) setOpen(p);
    } catch (e) {
      if (asked.current === path) setLocalErr(errText(e));
    }
  };
  const close = () => {
    asked.current = "";
    setOpen(null);
  };
  const pickFolder = async () => {
    const [p] = await pickFiles({ folders: true, multiple: false });
    if (p) void setFolder(p);
  };

  if (open)
    return (
      <div className="ft ql">
        <div className="row ql-head">
          <button className="icon-btn" aria-label="Back to the folder" title="Back to the folder" onClick={close}>
            <ArrowLeft />
          </button>
          <div className="grow ft-holder-main">
            <strong className="truncate">{open.name}</strong>
            <Details p={open} />
          </div>
          <Stepper files={files} path={open.path} onStep={(p) => void look(p)} />
          <FileActions path={open.path} onErr={setLocalErr} />
        </div>
        {err && <Notice>{err}</Notice>}
        <div className="ft-scroll">
          <PreviewView p={open} />
        </div>
      </div>
    );

  return (
    <div className="ft">
      <div className="row">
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
        <button className="btn sm" onClick={() => void pickFolder()}>
          <FolderOpen /> Other…
        </button>
      </div>
      {g && (
        <div className="row">
          <Seg label="Show" value={filter} onChange={(f) => (setFilter(f), setShown(PAGE))} options={(Object.keys(FILTERS) as Filter[]).map((f) => ({ value: f, label: `${FILTER_NAME[f]} ${counts[f]}` }))} />
          {g.total > MOST && <span className="faint">The first {MOST.toLocaleString()} of {g.total.toLocaleString()}</span>}
        </div>
      )}
      {err && <Notice>{err}</Notice>}
      {!folder ? (
        <button className="dropzone ft-drop" onClick={() => void pickFolder()}>
          <FileSearch width={26} height={26} aria-hidden />
          <span>Pick a folder above, or click here for another one.</span>
          <span className="faint">Photos show as thumbnails, text and code as their first lines. Click a file to see all of it.</span>
        </button>
      ) : busy ? (
        <Spinner />
      ) : (
        <div className="ft-scroll">
          <div className="fp-grid" ref={grid}>
            {visible.map((c) => (
              <button key={c.path} className="fp-card" onClick={() => (c.dir ? void setFolder(c.path) : void look(c.path))} title={c.name}>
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
  blurb: "See a folder as thumbnails.",
  icon: FileSearch,
  group: "Files",
  platforms: ["windows", "mac", "linux"],
  status: "ready",
  words: ["browse folder thumbnails", "explorer add-ons", "preview pane", "thumbnails", "svg preview", "markdown preview", "gallery"],
  Comp: FilePreviews,
};
