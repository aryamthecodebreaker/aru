import { Camera, Layers, Play, RefreshCw, Trash2, X } from "../../ui/icons";
import { useState } from "react";
import { api } from "../../lib/api";
import { useJsonSetting } from "../../lib/hooks";
import { createSession } from "../../lib/store";
import { IS_MAC } from "../../lib/platform";
import { Spinner } from "../../ui/controls";
import { miniMap } from "./wk/layouts";
import type { ToolCtx, ToolDef } from "./types";

type Rect = { x: number; y: number; w: number; h: number };
type AppWin = { name: string; path: string; aumid?: string | null; args: string; title: string; rect: Rect; state: string };
type AppSet = { id: string; name: string; apps: AppWin[] };
type Report = { moved: number; started: number; failed: string[] };

const KEY = "tool.app-sets.items";

function launchText(r: Report): [string, string | undefined] {
  const parts = [r.started && `started ${r.started}`, r.moved && `moved ${r.moved}`].filter(Boolean).join(", ");
  return [parts ? `Done: ${parts}` : "Nothing to do", r.failed.length ? `Couldn't open ${r.failed.join("; ")}` : undefined];
}

/** Launch a saved set by name (the command bar uses this too). */
export async function launchSet(set: AppSet): Promise<Report> {
  return api.tool<Report>("app-sets", "launch", { apps: set.apps });
}

/** Where the set's windows sit, drawn small. */
function SetMap({ apps }: { apps: AppWin[] }) {
  return (
    <span className="as-map" aria-hidden>
      {miniMap(apps.map((a) => a.rect)).map((z, i) => (
        <i key={i} style={{ left: `${z.x * 100}%`, top: `${z.y * 100}%`, width: `${z.w * 100}%`, height: `${z.h * 100}%` }} />
      ))}
    </span>
  );
}

const useDraft = createSession<AppSet | null>(null);

function AppSets({ flash, fail }: ToolCtx) {
  const [sets, setSets] = useJsonSetting<AppSet[]>(KEY, []);
  const [draft, setDraft] = useDraft();
  const [confirm, setConfirm] = useState<string | null>(null);
  const [busy, setBusy] = useState<string | null>(null);

  const capture = async (base?: AppSet) => {
    setBusy("capture");
    try {
      const apps = await api.tool<AppWin[]>("app-sets", "capture");
      setDraft({ id: base?.id ?? String(Date.now()), name: base?.name ?? `Set ${sets.length + 1}`, apps });
    } catch (e) {
      fail(e);
    } finally {
      setBusy(null);
    }
  };
  const save = () => {
    if (!draft || !draft.name.trim() || draft.apps.length === 0) return;
    const clean = { ...draft, name: draft.name.trim() };
    void setSets(sets.some((x) => x.id === clean.id) ? sets.map((x) => (x.id === clean.id ? clean : x)) : [...sets, clean]);
    setDraft(null);
  };
  const launch = async (set: AppSet) => {
    setBusy(set.id);
    try {
      const [title, body] = launchText(await launchSet(set));
      flash(title, body);
    } catch (e) {
      fail(e);
    } finally {
      setBusy(null);
    }
  };

  if (draft) {
    return (
      <div className="as">
        <div className="row">
          <input className="field grow" value={draft.name} onChange={(e) => setDraft({ ...draft, name: e.target.value })} aria-label="Set name" placeholder="Name, e.g. Work" autoFocus onFocus={(e) => e.target.select()} onKeyDown={(e) => e.key === "Enter" && !e.nativeEvent.isComposing && save()} />
          <button className="btn ghost sm" onClick={() => setDraft(null)}>
            Cancel
          </button>
          <button className="btn primary sm" onClick={save} disabled={!draft.name.trim() || draft.apps.length === 0}>
            Save set
          </button>
        </div>
        <p className="faint">These apps open where they are now. Take out any you don't want, then save.</p>
        <ul className="as-apps">
          {draft.apps.map((a, i) => (
            <li key={i} className="row">
              <span className="as-app grow">
                <b>{a.name}</b> <span className="faint">{a.title}</span>
              </span>
              <span className="num faint">{a.state === "max" ? "full screen" : `${a.rect.w}×${a.rect.h}`}</span>
              <button className="icon-btn" aria-label={`Leave out ${a.name}`} onClick={() => setDraft({ ...draft, apps: draft.apps.filter((_, j) => j !== i) })}>
                <X />
              </button>
            </li>
          ))}
          {draft.apps.length === 0 && <li className="muted">No apps left in this set.</li>}
        </ul>
      </div>
    );
  }

  return (
    <div className="as">
      <div className="row">
        <span className="muted grow">{sets.length ? `${sets.length} saved` : ""}</span>
        <button className={`btn sm ${sets.length ? "" : "primary"}`} onClick={() => void capture()} disabled={!!busy}>
          {busy === "capture" ? <Spinner /> : <Camera />} Save what's open
        </button>
      </div>
      <ul className="as-sets">
        {sets.map((set) => (
          <li key={set.id} className="as-set">
            <button className="btn primary sm" onClick={() => void launch(set)} disabled={!!busy} aria-label={`Open ${set.name}`}>
              {busy === set.id ? <Spinner /> : <Play />} Open
            </button>
            <SetMap apps={set.apps} />
            <span className="grow">
              <b>{set.name}</b>
              <span className="faint">{set.apps.map((a) => a.name).join(", ")}</span>
            </span>
            <button className="icon-btn" title="Save what's open now into this set" aria-label={`Update ${set.name} with what's open`} onClick={() => void capture(set)}>
              {busy === "capture" ? <Spinner size={14} /> : <RefreshCw />}
            </button>
            {confirm === set.id ? (
              <button className="btn sm danger" autoFocus onBlur={() => setConfirm(null)} onClick={() => (setConfirm(null), void setSets(sets.filter((x) => x.id !== set.id)).catch(fail))}>
                Delete
              </button>
            ) : (
              <button className="icon-btn" title="Delete" aria-label={`Delete ${set.name}`} onClick={() => setConfirm(set.id)}>
                <Trash2 />
              </button>
            )}
          </li>
        ))}
      </ul>
      {sets.length === 0 && (
        <ol className="sk-steps">
          <li>
            <b>Open your apps</b> and put their windows where you like them.
          </li>
          <li>
            <b>Save what's open</b> and give it a name, like Work.
          </li>
          <li>
            <b>One click</b> brings them all back, in the same places.
          </li>
        </ol>
      )}
      {sets.length > 0 && (
        <p className="faint">
          Apps already open are moved into place; the rest start up.{IS_MAC ? " Placing windows needs Accessibility access for Aru." : ""}
        </p>
      )}
    </div>
  );
}

// Owner: thread "Build window and keyboard tools".
export const tool: ToolDef = {
  id: "app-sets",
  name: "App sets",
  blurb: "Open several apps in their places.",
  icon: Layers,
  group: "Windows",
  platforms: ["windows", "mac", "linux"],
  linuxNeeds: "place",
  status: "ready",
  words: ["open apps together", "workspaces", "launch set", "open apps", "layout"],
  Comp: AppSets,
};
