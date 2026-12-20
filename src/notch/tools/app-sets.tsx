import { Camera, Layers, Pencil, Play, Plus, Trash2, X } from "lucide-react";
import { useState } from "react";
import { api, errText } from "../../lib/api";
import { useJsonSetting } from "../../lib/hooks";
import { IS_MAC } from "../../lib/platform";
import { Spinner } from "../../ui/controls";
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

function AppSets({ flash }: ToolCtx) {
  const [sets, setSets] = useJsonSetting<AppSet[]>(KEY, []);
  const [draft, setDraft] = useState<AppSet | null>(null);
  const [busy, setBusy] = useState<string | null>(null);

  const capture = async (base?: AppSet) => {
    setBusy("capture");
    try {
      const apps = await api.tool<AppWin[]>("app-sets", "capture");
      setDraft({ id: base?.id ?? String(Date.now()), name: base?.name ?? `Set ${sets.length + 1}`, apps });
    } catch (e) {
      flash(errText(e));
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
      flash(errText(e));
    } finally {
      setBusy(null);
    }
  };

  if (draft) {
    return (
      <div className="as">
        <div className="row">
          <input className="field grow" value={draft.name} onChange={(e) => setDraft({ ...draft, name: e.target.value })} aria-label="Set name" placeholder="Name, e.g. Work" autoFocus />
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
        <p className="muted grow">Open the apps you want and put their windows where you like, then save them as a set. One click brings the whole set back.</p>
        <button className="btn primary sm" onClick={() => void capture()} disabled={busy === "capture"}>
          {busy === "capture" ? <Spinner /> : <Camera />} Save what's open
        </button>
      </div>
      <ul className="as-sets">
        {sets.length === 0 && <li className="muted">No sets yet.</li>}
        {sets.map((set) => (
          <li key={set.id} className="as-set">
            <button className="btn primary sm" onClick={() => void launch(set)} disabled={!!busy} aria-label={`Open ${set.name}`}>
              {busy === set.id ? <Spinner /> : <Play />} Open
            </button>
            <span className="grow">
              <b>{set.name}</b> <span className="faint">{set.apps.map((a) => a.name).join(", ")}</span>
            </span>
            <button className="icon-btn" title="Save what's open now into this set" aria-label={`Update ${set.name} with what's open`} onClick={() => void capture(set)}>
              <Pencil />
            </button>
            <button className="icon-btn" aria-label={`Delete ${set.name}`} onClick={() => void setSets(sets.filter((x) => x.id !== set.id))}>
              <Trash2 />
            </button>
          </li>
        ))}
      </ul>
      {sets.length > 0 && (
        <p className="faint">
          <Plus width={12} /> Apps already open are moved into place; the rest start up.{IS_MAC ? " Placing windows needs Accessibility access for Aru." : ""}
        </p>
      )}
    </div>
  );
}

// Owner: thread "Build window and keyboard tools".
export const tool: ToolDef = {
  id: "app-sets",
  name: "App sets",
  blurb: "Open a set of apps in their places with one click.",
  icon: Layers,
  platforms: ["windows", "mac"],
  status: "ready",
  words: ["open apps together", "workspaces", "launch set", "open apps", "layout"],
  Comp: AppSets,
};
