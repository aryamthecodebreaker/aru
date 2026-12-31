import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { openUrl } from "@tauri-apps/plugin-opener";
import {
  ClipboardPaste,
  ClipboardType,
  FilePlus,
  FolderOpen,
  ImageUp,
  PackageOpen,
  Link2,
  Pin,
  PinOff,
  Pipette,
  Plus,
  Search,
  Trash2,
  Type,
  Wand2,
  X,
} from "../../ui/icons";
import { memo, useCallback, useEffect, useMemo, useRef, useState } from "react";
import { CHARACTERS, FACES, canDraw, useDrawable, useEmoji, type Emoji } from "../../lib/emoji";
import { searchEmoji } from "../../lib/emoji-search";
import { api, errText, type Clip, type Converted, type FontInfo } from "../../lib/api";
import { fontCss, fontDetail, fontStyle } from "../../lib/font";
import { isUrl, plural, relative, textMeta } from "../../lib/format";
import { savedLinkUrl } from "../../lib/links";
import { useAsync, useEvent, useJsonSetting, useNow, useSettings } from "../../lib/hooks";
import { useFeatures } from "../../lib/features";
import { createStore } from "../../lib/store";
import { Notice, Range, Seg, Spinner, Switch } from "../../ui/controls";
import { CollectControl } from "../../ui/collect";
import { collectState } from "../../lib/collect";
import type { PanelProps } from "./index";
import { CopyMark, UndoBar, useCopyFeedback, createUndo } from "../feedback";
import { pressFile } from "../dragout";
import { fileIcon } from "../fileicon";
import { pasteSource } from "../tools/paste-as";
import { baseName } from "../tools/files/shared";
import { onNotch, openTool } from "../tools/types";
import { FILE_MANAGER, IS_MAC } from "../../lib/platform";
import { ChromePicker, INCOGNITO, ProfileMark, openInChrome, targetName, useChromeProfiles } from "../chrome";

/** Files dropped on the notch while the converter is open. */
export const droppedFiles = createStore<string[]>([]);

// ---------------------------------------------------------------- clipboard

/** A copied hex colour shows its swatch. */
const COLOUR = /^#(?:[0-9a-f]{3}|[0-9a-f]{6})$/i;

export function ClipboardPanel({ go }: PanelProps) {
  const list = useAsync(() => api.clipHistory(), []);
  useEvent("clipboard:changed", () => void list.reload());
  const { s, set } = useSettings();
  const features = useFeatures();
  const [q, setQ] = useState("");
  const [kind, setKind] = useState<"all" | "text" | "links">("all");
  const [copiedId, setCopiedId] = useState<number | null>(null);
  const [err, setErr] = useState<string | null>(null);
  const { copied, copy: copyText, error: copyError } = useCopyFeedback();
  const now = useNow(30_000);
  const needle = q.trim().toLowerCase();
  // Kept between redraws: the open board is drawn again every 2 s.
  const items = useMemo(
    () =>
      (list.data ?? []).filter((c) => {
        if (kind === "links" && !isUrl(c.text)) return false;
        if (kind === "text" && isUrl(c.text)) return false;
        return !needle || c.text.toLowerCase().includes(needle);
      }),
    [list.data, kind, needle],
  );
  const copy = async (c: Clip, text = c.text) => {
    setErr(null);
    if (await copyText(text)) setCopiedId(c.id);
  };
  const latest = useRef<ClipAct>(() => {});
  latest.current = (what, c) => {
    if (what === "copy") return void copy(c);
    if (what === "clean") return void api.clipClean(c.text).then((clean) => (clean ? copy(c, clean) : setErr("Nothing to clean in that link.")));
    if (what === "pin") return void api.clipPin(c.id, !c.pinned).then(list.reload).catch((e) => setErr(errText(e)));
    if (what === "delete") return void api.clipDelete(c.id).then(list.reload).catch((e) => setErr(errText(e)));
    pasteSource.set(c.text);
    openTool.set("paste-as");
    go("tools");
  };
  const act = useCallback<ClipAct>((what, c) => latest.current(what, c), []);

  const st = collectState(s["clipboard_history"], s["clipboard_pause_until"], now).kind;
  const kept = features.on("track.clipboard");
  const reading = kept && st === "on";
  const paused = kept && st === "paused";

  return (
    <div className="clipp">
      <div className="row">
        <div className="search grow">
          <Search width={15} />
          <input className="field" placeholder="Search what you copied. Enter copies the top one." value={q} onChange={(e) => setQ(e.target.value)} aria-label="Search clipboard" onKeyDown={(e) => { if (e.key === "Enter" && !e.nativeEvent.isComposing && items[0]) void copy(items[0]); }} />
        </div>
        <Seg label="Filter" value={kind} onChange={setKind} options={[{ value: "all", label: "All" }, { value: "text", label: "Text" }, { value: "links", label: "Links" }]} />
        <label className="row">
          <Switch on={s["clean_links"] === "1"} onChange={(v) => void set("clean_links", v ? "1" : "0")} label="Clean tracking from copied links automatically" />
          <span className="muted">Auto-clean links</span>
        </label>
      </div>
      <CollectControl what="Remember what I copy" modeKey="clipboard_history" pauseKey="clipboard_pause_until" />
      {(err || copyError) && <Notice>{err ?? copyError}</Notice>}
      {!reading && (
        <p className="faint">
          Aru isn't reading your clipboard{paused ? " until the pause ends" : ""}, and link cleaning is paused too. What's below
          stays until you delete it.
        </p>
      )}
      {list.error ? <Notice>{list.error}</Notice> : list.data && !items.length && (
        <p className="muted" role="status">{list.data.length ? "No copies match. Try another search or filter." : "Clipboard history is empty."}</p>
      )}
      <ul className="list clip-list">
        {items.map((c) => (
          <ClipRow key={c.id} c={c} when={copied != null && copiedId === c.id ? null : relative(c.at * 1000, now)} act={act} />
        ))}
      </ul>
      <div className="row clip-foot">
        <span className="faint grow">Kept only on this computer. Passwords you copy can be saved too: pause first, or delete them. Clearing keeps pinned items.</span>
        <button className="btn ghost sm" onClick={() => void api.clipClear().then(list.reload).catch((e) => setErr(errText(e)))} disabled={!list.data?.some((c) => !c.pinned)}>
          Clear unpinned
        </button>
      </div>
    </div>
  );
}

type ClipAct = (what: "copy" | "clean" | "paste-as" | "pin" | "delete", c: Clip) => void;

/** One copy. A long one takes a while to draw and count, so it's drawn again
 *  only when it says something else. `when` is null just after copying it. */
const ClipRow = memo(
  function ClipRow({ c, when, act }: { c: Clip; when: string | null; act: ClipAct }) {
    const meta = useRef<HTMLSpanElement>(null);
    const link = isUrl(c.text);
    // The words are counted when the row is pointed at or focused. Set on the
    // element itself: Aru's tooltip reads the title in this same event.
    const counted = useRef<string | null>(null);
    const count = () => {
      if (!meta.current || counted.current === c.text) return;
      counted.current = c.text;
      const m = link ? null : textMeta(c.text);
      meta.current.title = m ? `${plural(m.words, "word")} · ${plural(m.chars, "char")}` : "Link";
    };
    return (
      <li className="clip">
        <button className="clip-body" onClick={() => act("copy", c)} onFocus={count} title="Copy again">
          {COLOUR.test(c.text.trim()) && <span className="clip-swatch" style={{ background: c.text.trim() }} aria-hidden />}
          <span className={`clip-text ${link ? "link" : ""}`}>{c.text.slice(0, 400)}</span>
          <span className="faint clip-meta" ref={meta} onPointerEnter={count}>
            {when ?? <span className="amber">Copied</span>}
          </span>
        </button>
        <div className="clip-actions">
          {link && (
            <button className="icon-btn" aria-label="Copy without tracking" title="Copy without tracking" onClick={() => act("clean", c)}>
              <Wand2 />
            </button>
          )}
          <button className="icon-btn" aria-label="Paste as…" title="Paste as plain text, JSON, another case…" onClick={() => act("paste-as", c)}>
            <ClipboardType />
          </button>
          <button className="icon-btn" aria-label={c.pinned ? "Unpin" : "Pin"} title={c.pinned ? "Unpin" : "Pin"} onClick={() => act("pin", c)}>
            {c.pinned ? <PinOff /> : <Pin />}
          </button>
          <button className="icon-btn" aria-label="Delete" title="Delete" onClick={() => act("delete", c)}>
            <Trash2 />
          </button>
        </div>
      </li>
    );
  },
  // Each reload brings new objects for the same copies.
  (a, b) => a.when === b.when && a.c.id === b.c.id && a.c.pinned === b.c.pinned && a.c.text === b.c.text && a.act === b.act,
);

// -------------------------------------------------------------------- shelf

type ShelfItem = { kind: "file" | "text"; value: string; at: number };
const useShelfUndo = createUndo<ShelfItem[]>();

export function ShelfPanel() {
  const [items, setItems] = useJsonSetting<ShelfItem[]>("shelf.items", []);
  const [err, setErr] = useState<string | null>(null);
  const { copied, copy, error: copyError } = useCopyFeedback();
  // The end of a drag is not a click.
  const dragged = useRef(false);
  // Files can land on the shelf while a dialog is open or an undo is on offer.
  const latest = useRef(items);
  latest.current = items;
  const put = (next: ShelfItem[]) => {
    setErr(null);
    return setItems(next).catch((e) => setErr(errText(e)));
  };
  const { undo, offerUndo } = useShelfUndo((cleared) => {
    const now = new Set(latest.current.map((i) => i.value));
    void put([...latest.current, ...cleared.filter((i) => !now.has(i.value))]);
  });
  const addFiles = async () => {
    try {
      const picked = await openDialog({ multiple: true });
      const paths = Array.isArray(picked) ? picked : picked ? [picked] : [];
      if (paths.length) add(paths.map((p) => ({ kind: "file", value: p, at: Date.now() })));
    } catch (e) {
      setErr(errText(e));
    }
  };
  const paste = async () => {
    try {
      const last = (await api.clipHistory())[0];
      if (last) add([{ kind: "text", value: last.text, at: Date.now() }]);
      else setErr("Your clipboard history is empty.");
    } catch (e) {
      setErr(errText(e));
    }
  };
  const add = (next: ShelfItem[]) => {
    const seen = new Set(latest.current.map((i) => i.value));
    const fresh = next.filter((i) => !seen.has(i.value) && seen.add(i.value));
    if (!fresh.length) return setErr("Already on the shelf.");
    void put([...fresh, ...latest.current]);
  };
  const clear = () => {
    const cleared = items;
    void put([]);
    offerUndo("Shelf cleared.", cleared);
  };
  return (
    <div className="shelf">
      <div className="row">
        <button className="btn sm" onClick={() => void addFiles()}>
          <FilePlus /> Add files
        </button>
        <button
          className="btn sm"
          onClick={() => void paste()}
        >
          <ClipboardPaste /> Paste
        </button>
        <span className="grow" />
        {items.length > 0 && (
          <button className="btn ghost sm" onClick={clear}>
            Clear shelf
          </button>
        )}
      </div>
      {(err || copyError) && <Notice>{err ?? copyError}</Notice>}
      <UndoBar undo={undo} />
      {items.length === 0 ? (
        <button className="dropzone" onClick={() => void addFiles()}>
          <PackageOpen width={26} height={26} />
          <span>Drag files onto the notch to park them here, or click to choose.</span>
          <span className="faint">They stay until you remove them. Nothing is moved or copied.</span>
        </button>
      ) : (
        <ul className="list">
          {items.map((i) => {
            const Kind = i.kind === "file" ? fileIcon(baseName(i.value)) : isUrl(i.value) ? Link2 : Type;
            return (
              <li key={i.value} className="shelf-item">
                {/* The row itself does the likely thing: open the file, or copy the text. */}
                <button
                  className="shelf-main grow"
                  title={i.kind === "file" ? `Open ${i.value}, or drag it into another app` : "Copy"}
                  onPointerDown={(e) => {
                    dragged.current = false;
                    if (i.kind !== "file") return;
                    const start = () => {
                      dragged.current = true;
                      setErr(null);
                    };
                    // The board may have folded away by then: say it on the pill too.
                    pressFile(e, i.value, start, (x) => {
                      setErr(errText(x));
                      onNotch.say?.(errText(x), baseName(i.value));
                    });
                  }}
                  onClick={(e) => {
                    // From the keyboard (detail 0) it's always meant.
                    if (dragged.current && e.detail) return;
                    if (i.kind === "file") void api.fileOpen(i.value).catch((x) => setErr(errText(x)));
                    else void copy(i.value);
                  }}
                >
                  <Kind width={16} className="faint" />
                  <span className="truncate">{i.kind === "file" ? baseName(i.value) : i.value}</span>
                </button>
                {i.kind === "file" ? (
                  <>
                    <button className="icon-btn" aria-label={`Show in ${FILE_MANAGER}`} title={`Show in ${FILE_MANAGER}`} onClick={() => api.showInFolder(i.value).catch((e) => setErr(errText(e)))}>
                      <FolderOpen />
                    </button>
                  </>
                ) : (
                  <button className="icon-btn" aria-label="Copy" title="Copy" onClick={() => void copy(i.value)}>
                    <CopyMark done={copied === i.value} />
                  </button>
                )}
                <button className="icon-btn" aria-label="Remove from shelf" title="Remove" onClick={() => void put(items.filter((x) => x.value !== i.value))}>
                  <X />
                </button>
              </li>
            );
          })}
        </ul>
      )}
    </div>
  );
}

// ---------------------------------------------------------------- converter

const IMAGE_EXT = ["png", "jpg", "jpeg", "bmp", "tif", "tiff", "gif", "webp"];

export function ConverterPanel() {
  const files = droppedFiles.use();
  const [format, setFormat] = useState("jpeg");
  const [quality, setQuality] = useState(85);
  const [side, setSide] = useState(0);
  const [busy, setBusy] = useState(false);
  const [results, setResults] = useState<Converted[]>([]);
  const images = files.filter((f) => IMAGE_EXT.includes(f.split(".").pop()?.toLowerCase() ?? ""));
  const skipped = files.length - images.length;
  const addImages = async () => {
    const picked = await openDialog({ multiple: true, filters: [{ name: "Images", extensions: IMAGE_EXT }] });
    const paths = Array.isArray(picked) ? picked : picked ? [picked] : [];
    droppedFiles.set((f) => [...new Set([...f, ...paths])]);
  };

  return (
    <div className="conv">
      <div className="conv-files">
        <div className="row">
          <button className="btn sm" disabled={busy} onClick={() => void addImages()}>
            <Plus /> Add images
          </button>
          {files.length > 0 && (
            <button className="btn ghost sm" disabled={busy} onClick={() => (droppedFiles.set([]), setResults([]))}>
              Clear
            </button>
          )}
        </div>
        {files.length === 0 ? (
          <button className="dropzone" onClick={() => void addImages()}>
            <ImageUp width={26} height={26} />
            <span>Drop images on the notch, or click to choose.</span>
          </button>
        ) : (
          <ul className="list">
            {files.map((f) => {
              const r = results.find((x) => x.src === f);
              return (
                <li key={f} className="conv-file">
                  <span className="truncate grow" title={f}>{baseName(f)}</span>
                  {r?.out && (
                    <button className="btn ghost sm" onClick={() => void api.showInFolder(r.out!)}>
                      <FolderOpen /> {baseName(r.out)}
                    </button>
                  )}
                  {r?.error && <span className="err truncate" title={r.error}>{r.error}</span>}
                  <button className="icon-btn" disabled={busy} aria-label={`Remove ${baseName(f)}`} title="Remove" onClick={() => droppedFiles.set((all) => all.filter((x) => x !== f))}>
                    <X />
                  </button>
                </li>
              );
            })}
          </ul>
        )}
        {skipped > 0 && <p className="faint">{skipped} file{skipped > 1 ? "s aren't images" : " isn't an image"} and will be skipped.</p>}
      </div>
      <div className="conv-opts">
        <h2 className="bay-h">Save as</h2>
        <Seg label="Format" value={format} onChange={setFormat} options={["jpeg", "png", "webp", "bmp", "tiff", "gif"].map((f) => ({ value: f, label: f.toUpperCase() }))} />
        {format === "jpeg" && (
          <>
            <h2 className="bay-h">Quality <span className="faint num">{quality}</span></h2>
            <Range label="JPEG quality" min={30} max={100} value={quality} onChange={setQuality} />
          </>
        )}
        <h2 className="bay-h">Longest side</h2>
        <Seg label="Longest side" value={side} onChange={setSide} options={[{ value: 0, label: "Original" }, { value: 2048, label: "2048" }, { value: 1280, label: "1280" }, { value: 800, label: "800" }]} />
        <button
          className="btn primary"
          disabled={!images.length || busy}
          onClick={async () => {
            setBusy(true);
            setResults([]);
            try {
              setResults(await api.imageConvert(images, format, quality, side));
            } catch (e) {
              setResults(images.map((src) => ({ src, out: null, error: errText(e) })));
            } finally {
              setBusy(false);
            }
          }}
        >
          {busy ? <Spinner /> : <ImageUp />} Convert {images.length || ""} {images.length === 1 ? "image" : "images"}
        </button>
        <p className="faint">Saved next to the originals. Nothing is overwritten.</p>
      </div>
    </div>
  );
}

// ------------------------------------------------------------------- colour

function hsl(r: number, g: number, b: number) {
  const [R, G, B] = [r / 255, g / 255, b / 255];
  const max = Math.max(R, G, B);
  const min = Math.min(R, G, B);
  const l = (max + min) / 2;
  let h = 0;
  let s = 0;
  if (max !== min) {
    const d = max - min;
    s = l > 0.5 ? d / (2 - max - min) : d / (max + min);
    h = max === R ? (G - B) / d + (G < B ? 6 : 0) : max === G ? (B - R) / d + 2 : (R - G) / d + 4;
    h *= 60;
  }
  return `hsl(${Math.round(h)} ${Math.round(s * 100)}% ${Math.round(l * 100)}%)`;
}

export function ColorPanel({ pickColor }: PanelProps) {
  // Notch.tsx records picks: the board is closed while you point.
  const [recent] = useJsonSetting<string[]>("color.recent", []);
  const { copied, copy, error } = useCopyFeedback();
  // A recent colour can be brought back to copy its RGB or HSL too.
  const [chosen, setChosen] = useState<string | null>(null);
  const cur = chosen && recent.includes(chosen) ? chosen : recent[0];
  const rgb = cur ? [1, 3, 5].map((i) => parseInt(cur.slice(i, i + 2), 16)) : null;
  return (
    <div className="colp">
      <div className="colp-main">
        <span className="colp-swatch" style={{ background: cur ?? "transparent" }} aria-hidden />
        {cur && rgb ? (
          <dl className="colp-formats">
            {[
              ["HEX", cur],
              ["RGB", `rgb(${rgb.join(", ")})`],
              ["HSL", hsl(rgb[0], rgb[1], rgb[2])],
            ].map(([k, v]) => (
              <div key={k}>
                <dt>{k}</dt>
                <dd className="num">{v}</dd>
                <button className="icon-btn" aria-label={`Copy ${v}`} onClick={() => copy(v)}>
                  <CopyMark done={copied === v} />
                </button>
              </div>
            ))}
          </dl>
        ) : (
          <p className="muted">No colour picked yet.</p>
        )}
      </div>
      <div className="colp-side">
        {error && <Notice>{error}</Notice>}
        <button className="btn primary" onClick={pickColor}>
          <Pipette /> Pick a colour
        </button>
        <p className="faint">
          {IS_MAC
            ? "A magnifier follows your pointer. Click to copy the colour's HEX, or press Esc to cancel."
            : "The notch shows the colour under your pointer. Click anywhere, or press Enter, to copy its HEX. Esc cancels. The click doesn't reach the app underneath."}
        </p>
        {recent.length > 1 && (
          <>
            <h2 className="bay-h">Recent</h2>
            <div className="colp-recent">
              {recent.map((h) => (
                <button key={h} className="colp-chip" style={{ background: h }} aria-label={`Copy ${h}`} aria-pressed={h === cur} title={`${h}. Click to copy`} onClick={() => (setChosen(h), void copy(h))} />
              ))}
            </div>
          </>
        )}
      </div>
    </div>
  );
}

// --------------------------------------------------------------------- font

export function FontPanel({ pickFont }: PanelProps) {
  // Notch.tsx records finds: the board is closed while you point.
  const [recent] = useJsonSetting<FontInfo[]>("font.recent", []);
  const { copied, copy, error } = useCopyFeedback();
  const [chosen, setChosen] = useState<string | null>(null);
  const cur = recent.find((f) => fontCss(f) === chosen) ?? recent[0];
  return (
    <div className="colp">
      <div className="colp-main">
        <span className="fontp-sample" style={cur ? fontStyle(cur) : undefined} aria-hidden>
          Aa
        </span>
        {cur ? (
          <dl className="colp-formats fontp-formats">
            {[
              ["Font", cur.family],
              ["Style", fontDetail(cur) || "Regular"],
              ["CSS", fontCss(cur)],
              ...(cur.sample ? [["Text", cur.sample]] : []),
            ].map(([k, v]) => (
              <div key={k}>
                <dt>{k}</dt>
                <dd title={v}>{v}</dd>
                <button className="icon-btn" aria-label={`Copy ${v}`} onClick={() => copy(v)}>
                  <CopyMark done={copied === v} />
                </button>
              </div>
            ))}
          </dl>
        ) : (
          <p className="muted">No font found yet.</p>
        )}
      </div>
      <div className="colp-side">
        {error && <Notice>{error}</Notice>}
        <button className="btn primary" onClick={pickFont}>
          <Type /> Find a font
        </button>
        <p className="faint">
          Point at any text: the notch names its font. Click, or press Enter, to copy the name. Esc cancels. Works in browsers, Office, Notepad and most apps; a few apps draw their own text and don't say.
          {IS_MAC ? " Needs Accessibility access the first time." : ""}
        </p>
        {recent.length > 1 && (
          <>
            <h2 className="bay-h">Recent</h2>
            <div className="fontp-recent">
              {recent.map((f) => (
                <button key={fontCss(f)} className="fontp-chip" style={fontStyle(f)} aria-pressed={f === cur} title={`${f.family} · ${fontDetail(f)}. Click to copy its name`} onClick={() => (setChosen(fontCss(f)), void copy(f.family))}>
                  {f.family}
                </button>
              ))}
            </div>
          </>
        )}
      </div>
    </div>
  );
}

// -------------------------------------------------------------------- emoji

const GROUPS = [
  { id: 0, label: "😀", name: "Smileys" },
  { id: 1, label: "👋", name: "People" },
  { id: 3, label: "🐶", name: "Animals" },
  { id: 4, label: "🍕", name: "Food" },
  { id: 5, label: "✈️", name: "Travel" },
  { id: 6, label: "⚽", name: "Activities" },
  { id: 7, label: "💡", name: "Objects" },
  { id: 8, label: "❤️", name: "Symbols" },
  { id: 9, label: "🏁", name: "Flags" },
  { id: CHARACTERS, label: "Ω", name: "Characters" },
  { id: FACES, label: ":)", name: "Text faces" },
];

const HANDS = ["✋", "✋🏻", "✋🏼", "✋🏽", "✋🏾", "✋🏿"];
const HAND_NAMES = ["No skin tone", "Light", "Medium-light", "Medium", "Medium-dark", "Dark"];

/** Text faces are wider than a cell: roughly how many they need. */
const cells = (e: Emoji) => (e.text && e.unicode.length > 2 ? { gridColumn: `span ${Math.min(6, Math.ceil(([...e.unicode].length * 10 + 16) / 38))}` } : undefined);

export function EmojiPanel() {
  const list = useEmoji();
  const [q, setQ] = useState("");
  const [group, setGroup] = useState(0);
  const [recent, setRecent] = useJsonSetting<string[]>("emoji.recent", []);
  const [tone, setTone] = useJsonSetting<number>("emoji.tone", 0);
  // What the row under the search shows instead of the recent ones: every
  // skin tone to pick from, or every version of one emoji.
  const [row, setRow] = useState<"tones" | Emoji | null>(null);
  const rowEl = useRef<HTMLDivElement>(null);
  const toneBtn = useRef<HTMLButtonElement>(null);
  const opener = useRef<Element | null>(null);
  const open = (to: "tones" | Emoji) => {
    opener.current = document.activeElement;
    setRow(to);
  };
  // The row takes the button that has the keyboard along with it, so hand that back.
  const close = () => {
    const inside = rowEl.current?.contains(document.activeElement);
    setRow(null);
    if (inside) (opener.current instanceof HTMLElement && opener.current !== document.body && opener.current.isConnected ? opener.current : toneBtn.current)?.focus();
  };
  useEffect(() => {
    if (!row) return;
    // Esc closes the row, and only the row.
    const key = (e: KeyboardEvent) => {
      if (e.key !== "Escape" || e.isComposing) return;
      e.preventDefault();
      e.stopPropagation();
      close();
    };
    window.addEventListener("keydown", key, true);
    return () => window.removeEventListener("keydown", key, true);
  }, [row]);
  const { copied, copy, error } = useCopyFeedback();
  const searching = q.trim() !== "";
  const wanted = useMemo(() => {
    if (!list) return [];
    return searching ? searchEmoji(list, q) : list.all.filter((e) => e.group === group);
  }, [list, q, searching, group]);
  const { shown, done } = useDrawable(wanted, searching ? 160 : undefined, tone);
  const pick = async (u: string) => {
    if (await copy(u)) void setRecent([u, ...recent.filter((x) => x !== u)].slice(0, 24));
  };
  const versions = (e: Emoji) => {
    const whole = list?.all.find((x) => x.unicode === e.unicode || x.skins?.includes(e.unicode));
    if (whole?.skins) open(whole);
    return !!whole?.skins;
  };
  return (
    <div className="emo">
      <div className="row">
        <div className="search grow">
          <Search width={15} />
          <input className="field" placeholder="Search emoji, e.g. lol, good luck, wfh" value={q} onChange={(e) => (setQ(e.target.value), setRow(null))} aria-label="Search emoji" onKeyDown={(e) => { if (e.key === "Enter" && !e.nativeEvent.isComposing && q.trim() && shown[0]) void pick(shown[0].unicode); }} />
        </div>
        <div className="emo-groups" role="tablist" aria-label="Emoji groups">
          {GROUPS.map((g) => (
            <button key={g.id} role="tab" aria-selected={!searching && g.id === group} aria-label={g.name} data-tip={g.name} onClick={() => (setQ(""), setRow(null), setGroup(g.id))}>
              {g.label}
            </button>
          ))}
        </div>
        <div className="emo-groups emo-tone">
          <button ref={toneBtn} aria-label="Skin tone" data-tip="Skin tone" aria-expanded={row === "tones"} onClick={() => (row === "tones" ? close() : open("tones"))}>
            {HANDS[tone] ?? HANDS[0]}
          </button>
        </div>
      </div>
      {row === "tones" ? (
        <div ref={rowEl} className="emo-recent" role="group" aria-label="Skin tone">
          <span className="faint">Skin tone</span>
          {HANDS.map((h, i) => (
            <button key={h} aria-label={HAND_NAMES[i]} title={HAND_NAMES[i]} aria-pressed={i === tone} onClick={() => (void setTone(i), close())}>
              {h}
            </button>
          ))}
        </div>
      ) : row ? (
        <div ref={rowEl} className="emo-recent all" role="group" aria-label={`Every ${row.label}`}>
          <span className="faint">Every {row.label}</span>
          {[row.unicode, ...(row.skins ?? [])].filter(canDraw).map((u) => (
            <button key={u} onClick={() => pick(u)} aria-label={`Copy ${u}`} className={copied === u ? "copied" : ""}>
              {u}
            </button>
          ))}
        </div>
      ) : (
        recent.length > 0 &&
        !searching && (
          <div className="emo-recent">
            <span className="faint">Recent</span>
            {recent.map((u) => (
              <button key={u} onClick={() => pick(u)} aria-label={`Copy ${u}`} className={copied === u ? "copied" : ""}>
                {u}
              </button>
            ))}
          </div>
        )
      )}
      <div className="emo-grid" aria-live="polite" aria-busy={!list || !done}>
        {error && <Notice>{error}</Notice>}
        {!list && <Spinner />}
        {list && done && shown.length === 0 && <p className="muted">No emoji match “{q}”.</p>}
        {shown.map((e) => (
          <button
            key={e.unicode}
            onClick={() => pick(e.unicode)}
            onContextMenu={(ev) => (ev.preventDefault(), versions(e))}
            onKeyDown={(ev) => {
              if (ev.key !== "Enter" || !ev.shiftKey) return;
              ev.preventDefault();
              if (versions(e)) requestAnimationFrame(() => rowEl.current?.querySelector("button")?.focus());
            }}
            title={e.skins ? `${e.label} · right-click or Shift+Enter for every skin tone` : e.label}
            aria-label={`Copy ${e.label}`}
            className={`${e.text ? "text" : ""} ${copied === e.unicode ? "copied" : ""}`}
            style={cells(e)}
          >
            {e.unicode}
          </button>
        ))}
      </div>
    </div>
  );
}

// -------------------------------------------------------------------- links

/** chrome: a Chrome profile dir, or "incognito"; absent = default browser. */
type SavedLink = { name: string; url: string; chrome?: string };
const ENGINES = [
  { id: "google", label: "Google", url: "https://www.google.com/search?q=" },
  { id: "ddg", label: "DuckDuckGo", url: "https://duckduckgo.com/?q=" },
  { id: "perplexity", label: "Perplexity", url: "https://www.perplexity.ai/search?q=" },
  { id: "youtube", label: "YouTube", url: "https://www.youtube.com/results?search_query=" },
  { id: "github", label: "GitHub", url: "https://github.com/search?q=" },
];
const SUGGEST: SavedLink[] = [
  { name: "GitHub", url: "https://github.com" },
  { name: "Gmail", url: "https://mail.google.com" },
  { name: "YouTube", url: "https://youtube.com" },
  { name: "Claude", url: "https://claude.ai" },
  { name: "Vercel", url: "https://vercel.com/dashboard" },
  { name: "X", url: "https://x.com" },
];

export function LinksPanel() {
  const [links, setLinks] = useJsonSetting<SavedLink[]>("links.items", []);
  const { s, set } = useSettings();
  const profiles = useChromeProfiles();
  const showChrome = !!profiles && s["links.chrome"] !== "hidden";
  const engine = s["links.engine"] || "google";
  const [q, setQ] = useState("");
  const [adding, setAdding] = useState(false);
  const [name, setName] = useState("");
  const [url, setUrl] = useState("");
  const [openIn, setOpenIn] = useState("");
  // The Chrome picker: for Chrome itself (url null) or one saved link.
  const [pick, setPick] = useState<{ url: string | null; label: string } | null>(null);
  const [err, setErr] = useState<string | null>(null);
  const e = ENGINES.find((x) => x.id === engine) ?? ENGINES[0];
  const chromeGo = (target: string, u: string | null) => {
    setErr(null);
    // Links saved before the parsed address was kept may still hold a raw space; Chrome refuses those.
    void openInChrome(target, u && (savedLinkUrl(u) ?? u))
      .then(() => setPick(null))
      .catch((x) => setErr(errText(x)));
  };
  const open = (l: SavedLink) => {
    setErr(null);
    if (l.chrome && profiles) chromeGo(l.chrome, l.url);
    else void openUrl(l.url).catch((x) => setErr(errText(x)));
  };
  const where = (l: SavedLink) => {
    if (!l.chrome) return null;
    return targetName(l.chrome, profiles) ?? "a Chrome profile that's gone";
  };
  return (
    <div className="links">
      <form
        className="links-search"
        onSubmit={(ev) => {
          ev.preventDefault();
          if (!q.trim()) return;
          setErr(null);
          void openUrl(e.url + encodeURIComponent(q.trim()))
            .then(() => setQ((current) => current === q ? "" : current))
            .catch((x) => setErr(errText(x)));
        }}
      >
        <Seg label="Search engine" value={engine} onChange={(v) => void set("links.engine", v)} options={ENGINES.map((x) => ({ value: x.id, label: x.label }))} />
        <div className="row">
          <input className="field" placeholder={`Search ${e.label}`} value={q} onChange={(ev) => setQ(ev.target.value)} aria-label={`Search ${e.label}`} />
          <button className="btn primary" disabled={!q.trim()}>Search</button>
        </div>
      </form>
      <div className="row">
        <h2 className="bay-h grow">Your links</h2>
        {profiles && !showChrome && (
          <button className="btn sm ghost" onClick={() => void set("links.chrome", "")}>
            <Plus /> Chrome
          </button>
        )}
        <button className="btn sm" onClick={() => setAdding((a) => !a)}>
          <Plus /> Add link
        </button>
      </div>
      {adding && (
        <form
          className="row links-add"
          onSubmit={(ev) => {
            ev.preventDefault();
            if (!url.trim()) return;
            const u = savedLinkUrl(url);
            if (!u) {
              setErr("Enter a valid website address, like example.com.");
              return;
            }
            const host = new URL(u).hostname.replace(/^www\./, "");
            setErr(null);
            void setLinks([...links.filter((x) => (savedLinkUrl(x.url) ?? x.url) !== u), { name: name.trim() || host, url: u, ...(openIn ? { chrome: openIn } : {}) }]);
            setName("");
            setUrl("");
            setOpenIn("");
            setAdding(false);
          }}
        >
          <input className="field" placeholder="Name" value={name} onChange={(ev) => setName(ev.target.value)} aria-label="Link name" />
          <input className="field" placeholder="example.com" value={url} onChange={(ev) => setUrl(ev.target.value)} aria-label="Link address" autoFocus />
          {profiles && (
            <select className="field" value={openIn} onChange={(ev) => setOpenIn(ev.target.value)} aria-label="Open in">
              <option value="">Default browser</option>
              {profiles.map((p) => (
                <option key={p.dir} value={p.dir}>
                  Chrome: {p.name}
                </option>
              ))}
              <option value={INCOGNITO}>Chrome: Incognito</option>
            </select>
          )}
          <button className="btn primary" disabled={!url.trim()}>Save</button>
        </form>
      )}
      {(links.length > 0 || showChrome) && (
        <div className="link-grid">
          {showChrome && profiles && (
            <div className="link-tile">
              <button
                className={`link-open${pick && pick.url === null ? " on" : ""}`}
                onClick={() => setPick((p) => (p && p.url === null ? null : { url: null, label: "Chrome" }))}
                title="Pick a Chrome profile, or Incognito"
                aria-expanded={!!pick && pick.url === null}
              >
                <span className="pstack" aria-hidden>
                  {profiles.slice(0, 3).map((p) => (
                    <ProfileMark key={p.dir} profile={p} size={20} />
                  ))}
                </span>
                <span className="truncate">Chrome</span>
              </button>
              <button className="icon-btn link-x" aria-label="Hide Chrome" onClick={() => (setPick(null), void set("links.chrome", "hidden"))}>
                <X />
              </button>
            </div>
          )}
          {links.map((l) => {
            const w = where(l);
            const prof = l.chrome === INCOGNITO ? INCOGNITO : profiles?.find((p) => p.dir === l.chrome);
            return (
              <div key={l.url} className="link-tile">
                <button
                  className={`link-open${pick?.url === l.url ? " on" : ""}`}
                  onClick={() => open(l)}
                  onContextMenu={(ev) => {
                    if (!profiles) return;
                    ev.preventDefault();
                    setPick({ url: l.url, label: l.name });
                  }}
                  title={`${l.url}${w ? ` · opens in Chrome: ${w}` : ""}${profiles ? "\nRight-click to pick a Chrome profile" : ""}`}
                >
                  <span className="link-mark" aria-hidden>
                    {l.name.slice(0, 1).toUpperCase()}
                    {prof && <ProfileMark profile={prof} size={14} />}
                  </span>
                  <span className="truncate">{l.name}</span>
                </button>
                <button className="icon-btn link-x" aria-label={`Remove ${l.name}`} onClick={() => void setLinks(links.filter((x) => x.url !== l.url))}>
                  <X />
                </button>
              </div>
            );
          })}
        </div>
      )}
      {pick && profiles && (
        <ChromePicker
          profiles={profiles}
          url={pick.url}
          label={pick.label}
          onPick={(t) => chromeGo(t, pick.url)}
          onClose={() => setPick(null)}
        />
      )}
      {err && <Notice>{err}</Notice>}
      {links.length === 0 && !adding && (
        <div className="links-empty">
          <p className="muted">The few sites you actually live in. Add your own, or start with these:</p>
          <div className="row wrap">
            {SUGGEST.map((l) => (
              <button key={l.url} className="btn sm" onClick={() => void setLinks([...links, l])}>
                <Plus /> {l.name}
              </button>
            ))}
          </div>
        </div>
      )}
    </div>
  );
}
