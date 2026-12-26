import { Copy, MonitorSmartphone, RefreshCw } from "../../ui/icons";
import { useEffect, useState } from "react";
import { api, on } from "../../lib/api";
import { useSettings } from "../../lib/hooks";
import { Seg, Switch } from "../../ui/controls";
import type { ToolCtx, ToolDef } from "./types";

type Peer = { name: string; addr: string };
type Status = {
  on: boolean;
  code: string;
  side: string;
  name: string;
  connected: string | null;
  mode: "local" | "sending" | "receiving";
  error: string | null;
  found: Peer[];
  side_mismatch: boolean;
};

const K = "tool.share-mouse.";

function ShareMouse({ flash, fail }: ToolCtx) {
  const { s, set } = useSettings();
  const [st, setSt] = useState<Status | null>(null);
  const [code, setCode] = useState(s[`${K}code`] ?? "");
  const [peer, setPeer] = useState(s[`${K}peer`] ?? "");
  const side = s[`${K}side`] || "right";
  // Settings can arrive after the first render.
  useEffect(() => setCode(s[`${K}code`] ?? ""), [s[`${K}code`]]);
  useEffect(() => setPeer(s[`${K}peer`] ?? ""), [s[`${K}peer`]]);
  const clip = s[`${K}clipboard`] !== "0";

  useEffect(() => {
    void api.tool<Status>("share-mouse", "status").then(setSt).catch(() => {});
    const off = on<Status>("share-mouse:status", setSt);
    const id = window.setInterval(() => void api.tool<Status>("share-mouse", "status").then(setSt).catch(() => {}), 3000);
    return () => (off(), window.clearInterval(id));
  }, []);

  const apply = () =>
    api
      .tool<Status>("share-mouse", "apply")
      .then(setSt)
      .catch(fail);
  const save = async (key: string, v: string, restart = true) => {
    await set(K + key, v);
    if (restart && st?.on) await apply();
  };
  const turn = async (v: boolean) => {
    if (v && !code.trim()) {
      const c = await api.tool<string>("share-mouse", "new_code");
      setCode(c);
      await set(`${K}code`, c);
    }
    await set(`${K}on`, v ? "1" : "0");
    await apply();
  };

  const status = !st?.on
    ? "Off"
    : st.connected
      ? st.mode === "sending"
        ? `Driving ${st.connected}`
        : st.mode === "receiving"
          ? `${st.connected} is driving this PC`
          : `Linked with ${st.connected}`
      : "Waiting for the other computer…";

  const edge = side === "above" ? "top" : side === "below" ? "bottom" : side;

  return (
    <div className="smk">
      <div className="row">
        <Switch on={!!st?.on} onChange={(v) => void turn(v).catch(fail)} label="Share mouse and keyboard" />
        <b className={st?.connected ? "sm-live" : ""}>{status}</b>
        <span className="grow" />
        {st && <span className="faint">This PC is {st.name}</span>}
      </div>
      {st?.error && <p className="err">{st.error}</p>}
      {st?.side_mismatch && <p className="err">The other computer says it's on the same side as this one. Set them opposite (one Left, one Right).</p>}
      <ol className="sk-steps">
        <li>
          <b>Same code on both</b>
          <div className="row">
            <input
              className="field mono grow"
              value={code}
              onChange={(e) => setCode(e.target.value.toUpperCase())}
              onBlur={() => void save("code", code.trim()).catch(fail)}
              placeholder="ABCD-EFGH"
              aria-label="Pairing code"
              spellCheck={false}
            />
            <button className="icon-btn" aria-label="Copy the code" title="Copy the code" disabled={!code.trim()} onClick={() => void api.clipCopy(code.trim()).then(() => flash("Code copied", "Type it into Aru on the other computer"), fail)}>
              <Copy />
            </button>
            <button
              className="icon-btn"
              aria-label="Make a new code"
              title="Make a new code"
              onClick={() => void api.tool<string>("share-mouse", "new_code").then((c) => (setCode(c), save("code", c))).catch(fail)}
            >
              <RefreshCw />
            </button>
          </div>
        </li>
        <li>
          <b>The other PC is on the</b>
          <Seg
            label="Where the other computer is"
            value={side}
            onChange={(v) => void save("side", v).catch(fail)}
            options={[
              { value: "left", label: "Left" },
              { value: "right", label: "Right" },
              { value: "above", label: "Top" },
              { value: "below", label: "Bottom" },
            ]}
          />
        </li>
        <li>
          <b>Its address, on one of them</b>
          <input
            className="field mono"
            value={peer}
            onChange={(e) => setPeer(e.target.value)}
            onBlur={() => void save("peer", peer.trim()).catch(fail)}
            placeholder="192.168.1.20 or its name"
            aria-label="Other computer's address"
            spellCheck={false}
          />
          {st?.found.map((p) => (
            <button key={p.addr} className="btn sm" disabled={peer === p.addr} onClick={() => (setPeer(p.addr), void save("peer", p.addr).catch(fail))} title={p.addr}>
              {peer === p.addr ? `Using ${p.name}` : `Use ${p.name}`}
            </button>
          ))}
        </li>
      </ol>
      <label className="row">
        <Switch on={clip} onChange={(v) => void save("clipboard", v ? "1" : "0").catch(fail)} label="Share copied text" />
        <span>Copied text follows the mouse to the other computer</span>
      </label>
      <p className="faint">
        Push the pointer off the {edge} edge to use the other computer, and back to return. <kbd>Ctrl</kbd> + <kbd>Alt</kbd> + <kbd>Home</kbd> always brings the mouse back. Both PCs need Aru with this switched on;
        Windows may ask to let Aru use private networks. Everything stays on your network, encrypted with the code.
      </p>
    </div>
  );
}

// Owner: thread "Build window and keyboard tools".
export const tool: ToolDef = {
  id: "share-mouse",
  name: "Share mouse and keyboard",
  blurb: "One mouse and keyboard for two PCs.",
  icon: MonitorSmartphone,
  group: "Keys",
  platforms: ["windows"],
  status: "ready",
  isOn: ({ s }) => s["tool.share-mouse.on"] === "1",
  words: ["share keyboard across computers", "mouse without borders", "kvm", "two computers", "synergy", "barrier"],
  Comp: ShareMouse,
};
