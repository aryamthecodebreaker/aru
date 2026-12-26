import { PanelLeft } from "../../ui/icons";
import { useState } from "react";
import { api, errText, type ChromeProfile } from "../../lib/api";
import { usePoll } from "../../lib/hooks";
import { Spinner, Switch } from "../../ui/controls";
import { ProfileMark } from "../chrome";
import type { ToolCtx, ToolDef } from "./types";

type Row = ChromeProfile & { gmail: boolean; side: boolean; open: boolean; pending: boolean; old: boolean };

const note = (r: Row) => (r.old ? "Update Chrome to get side tabs" : r.pending ? "Moves when you next open it" : null);

function ChromeTabs({ fail }: ToolCtx) {
  const { data: rows, error, reload, set } = usePoll(() => api.tool<Row[] | null>("chrome-tabs", "list"), 3000);
  const [busy, setBusy] = useState<string[]>([]);

  const move = async (dirs: string[], on: boolean) => {
    if (busy.length) return;
    setBusy(dirs);
    try {
      set(await api.tool<Row[] | null>("chrome-tabs", "set", { dirs, on }));
    } catch (e) {
      fail(e);
      await reload();
    } finally {
      setBusy([]);
    }
  };

  if (error && !rows) return <p className="muted">{errText(error)}</p>;
  if (rows === undefined) return <Spinner />;
  if (rows === null) return <p className="muted">Google Chrome isn't installed on this computer.</p>;

  const gmails = rows.filter((r) => r.gmail);
  const others = rows.filter((r) => !r.gmail);
  const groups = [
    { name: "All Gmails", rows: gmails },
    { name: gmails.length ? "All other accounts" : "All profiles", rows: others },
  ].filter((g) => g.rows.length);

  return (
    <div className="ctabs">
      <p className="faint">On puts Chrome's tabs down the side, off puts them back on top. Open windows change straight away.</p>
      {groups.map((g) => {
        const on = g.rows.filter((r) => r.side).length;
        return (
          <section key={g.name} className="ctabs-group">
            <label className="ctabs-row all">
              <span className="grow bay-h">{g.name}</span>
              <span className="faint">
                {on} of {g.rows.length} on the side
              </span>
              <Switch on={on === g.rows.length} label={g.name} onChange={(v) => void move(g.rows.map((r) => r.dir), v)} />
            </label>
            {g.rows.map((r) => (
              <label key={r.dir} className="ctabs-row" aria-busy={busy.includes(r.dir)}>
                <ProfileMark profile={r} />
                <span className="grow ctabs-who">
                  <span className="truncate">{r.name}</span>
                  <span className="faint truncate" title={r.email ?? undefined}>
                    {r.email ?? "Not signed in"}
                  </span>
                </span>
                {note(r) && <span className="faint ctabs-note">{note(r)}</span>}
                <Switch on={r.side} label={`Side tabs for ${r.email ?? r.name}`} onChange={(v) => void move([r.dir], v)} />
              </label>
            ))}
          </section>
        );
      })}
    </div>
  );
}

export const tool: ToolDef = {
  id: "chrome-tabs",
  name: "Chrome side tabs",
  blurb: "Tabs on the side or on top, for each Gmail.",
  icon: PanelLeft,
  group: "Windows",
  platforms: ["windows"],
  status: "ready",
  words: ["vertical tabs", "horizontal tabs", "sidebar tabs", "google chrome tabs", "gmail profiles", "move tabs to the side"],
  Comp: ChromeTabs,
};
