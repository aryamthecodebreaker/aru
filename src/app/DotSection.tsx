import { useEffect, useMemo, useState, type ReactNode } from "react";
import { api } from "../lib/api";
import { useJsonSetting, useSettings } from "../lib/hooks";
import { MOMENTS, type Mood } from "../notch/dot";
import { DOT_DEFAULT, DOT_KEY, dotLook, PETS, posesOf, tidyName, type DotLook, type Pet } from "../notch/dotlook";
import { DotShow } from "../notch/dotshow";
import { TICKER_KEYS, type TickerKey } from "../notch/ticker";
import { Seg, Switch } from "../ui/controls";
import { Check, Play } from "../ui/icons";

const COLORS = [
  { value: "", name: "Amber", paint: "var(--amber)" },
  { value: "#ff5b4a", name: "Red", paint: "#ff5b4a" },
  { value: "#ff8ac2", name: "Pink", paint: "#ff8ac2" },
  { value: "#7dff9a", name: "Green", paint: "#7dff9a" },
  { value: "#6ad7ff", name: "Ice", paint: "#6ad7ff" },
  { value: "#b79cff", name: "Violet", paint: "#b79cff" },
  { value: "#ffffff", name: "White", paint: "#ffffff" },
  { value: "rainbow", name: "Rainbow", paint: "conic-gradient(#ff5b4a, #ffd84a, #7dff9a, #6ad7ff, #b79cff, #ff5b4a)" },
];

/** Everything about Dot, with the pill's own sign as the preview. */
export function DotSection({ Row }: { Row: (p: { label: ReactNode; hint?: ReactNode; wide?: boolean; children?: ReactNode }) => ReactNode }) {
  const { s, set } = useSettings();
  const [ticker, setTicker] = useJsonSetting<TickerKey[]>("ticker.items", [...TICKER_KEYS]);
  const saved = s[DOT_KEY];
  const look = useMemo(() => dotLook(saved), [saved]);
  const change = (part: Partial<DotLook>) => void set(DOT_KEY, JSON.stringify({ ...look, ...part }));
  const [show, setShow] = useState<{ mood: Mood; n: number }>({ mood: "walk", n: 0 });
  const play = (mood: Mood) => setShow((x) => ({ mood, n: x.n + 1 }));
  // Typed letters stay as typed; what's saved is the tidy name.
  const [name, setName] = useState(look.name);
  useEffect(() => setName((n) => (n.trim() === look.name ? n : look.name)), [look.name]);

  // The switch is the folder Aru puts in Claude Code's, so ask for it.
  const [cat, setCat] = useState<boolean | null>(null);
  const [catErr, setCatErr] = useState<string | null>(null);
  useEffect(() => void api.terminalCat().then(setCat, () => {}), []);
  const putCat = async (on: boolean) => {
    try {
      await api.terminalCatSet(on ? { name: look.name, color: look.color, poses: posesOf(look) } : null);
      setCat(on);
      setCatErr(null);
    } catch (e) {
      setCatErr(String(e));
    }
  };
  // It wears what's chosen here.
  useEffect(() => {
    if (cat) void putCat(true);
  }, [saved]); // eslint-disable-line react-hooks/exhaustive-deps

  return (
    <>
      <Row wide label={look.name || "Dot"} hint="A tiny creature that drops by between the ticker's readings, then holds still">
        <div className="dot-preview">
          <DotShow key={`${show.n}|${saved}`} mood={show.mood} look={look} dot={4} className="grow" />
          <button className="btn ghost sm" onClick={() => play(show.mood)}>
            <Play aria-hidden /> Again
          </button>
        </div>
      </Row>
      {/* Readings picked before Dot existed leave it out, so its switch is here too, not only under Ticker. */}
      <Row
        label="Show in the notch"
        hint={s["message.on"] === "1" && s["message.text"] ? "Your own message is on the notch now. It comes by again once that's off" : "It takes a turn between the ticker's readings"}
      >
        <Switch on={ticker.includes("dot")} onChange={(on) => void setTicker(TICKER_KEYS.filter((k) => (k === "dot" ? on : ticker.includes(k))))} label="Show in the notch" />
      </Row>
      <Row
        label="Show in the terminal"
        hint={catErr ?? (cat ? "It sits above the prompt in every Claude Code session you start from now on" : "Above the prompt in Claude Code. It types along, cheers when Claude is done, and naps when nothing happens")}
      >
        <Switch on={!!cat} onChange={(on) => void putCat(on)} label="Show in the terminal" />
      </Row>
      <Row label="Name" hint="It says its name on quiet walks">
        <input
          className="field"
          value={name}
          placeholder="Dot"
          aria-label="Name"
          onChange={(e) => {
            const next = tidyName(e.target.value);
            setName(next);
            setShow((x) => ({ ...x, mood: "walk" }));
            change({ name: next.trim() });
          }}
        />
      </Row>
      <Row wide label="Animal">
        <div className="chips" role="group" aria-label="Animal">
          {([...Object.entries(PETS).map(([id, p]) => [id, p.label]), ["own", "Draw your own"]] as [Pet, string][]).map(([id, label]) => (
            <button key={id} className={`chip ${look.pet === id ? "on" : ""}`} aria-pressed={look.pet === id} onClick={() => change({ pet: id })}>
              {look.pet === id && <Check aria-hidden />}
              {label}
            </button>
          ))}
        </div>
      </Row>
      {look.pet === "own" && (
        <Row wide label="Your drawing" hint="Click the lights, or drag across them. The bottom row is its feet">
          <DrawGrid rows={look.own} onChange={(own) => change({ own })} />
        </Row>
      )}
      <Row wide label="Colour">
        <div className="msgp-colors" role="group" aria-label="Colour">
          {COLORS.map((c) => (
            <button key={c.name} aria-label={c.name} title={c.name} aria-pressed={look.color === c.value} style={{ background: c.paint }} onClick={() => change({ color: c.value })} />
          ))}
        </div>
      </Row>
      <Row label="Visits" hint="How often it comes by">
        <Seg
          label="Visits"
          value={look.every}
          onChange={(every) => change({ every })}
          options={[
            { value: 1, label: "Every round" },
            { value: 3, label: "Now and then" },
            { value: 10, label: "Rarely" },
          ]}
        />
      </Row>
      <Row label="Pace">
        <Seg
          label="Pace"
          value={look.speed}
          onChange={(speed) => change({ speed })}
          options={[
            { value: "calm", label: "Calm" },
            { value: "normal", label: "Normal" },
            { value: "quick", label: "Quick" },
          ]}
        />
      </Row>
      <Row wide label="It reacts to" hint="Turn one on to see what it does. With none on, it goes for walks">
        <div className="chips" role="group" aria-label="It reacts to">
          {Object.entries(MOMENTS).map(([id, m]) => {
            const on = !look.off.includes(id);
            return (
              <button
                key={id}
                className={`chip ${on ? "on" : ""}`}
                aria-pressed={on}
                onClick={() => {
                  play(on ? "walk" : m.moods[0]);
                  change({ off: on ? [...look.off, id] : look.off.filter((x) => x !== id) });
                }}
              >
                {on && <Check aria-hidden />}
                {m.label}
              </button>
            );
          })}
        </div>
      </Row>
      {JSON.stringify(look) !== JSON.stringify(DOT_DEFAULT) && (
        <Row label="Start over" hint="Back to the amber cat called Dot. Your drawing is cleared too">
          <button className="btn" onClick={() => void set(DOT_KEY, "")}>
            Reset
          </button>
        </Row>
      )}
    </>
  );
}

/** Nine lights by seven, painted with the pointer or one by one from the keyboard. */
function DrawGrid({ rows, onChange }: { rows: string[]; onChange: (rows: string[]) => void }) {
  // Kept here while a stroke goes on, and saved once when it ends.
  const [now, setNow] = useState(rows);
  const [paint, setPaint] = useState<string | null>(null);
  useEffect(() => setNow(rows), [rows]);
  const put = (from: string[], y: number, x: number, to: string) => from.map((r, i) => (i === y ? r.slice(0, x) + to + r.slice(x + 1) : r));
  useEffect(() => {
    if (paint == null) return;
    const end = () => {
      setPaint(null);
      onChange(now);
    };
    window.addEventListener("pointerup", end);
    window.addEventListener("pointercancel", end);
    return () => {
      window.removeEventListener("pointerup", end);
      window.removeEventListener("pointercancel", end);
    };
  }, [paint, now]); // eslint-disable-line react-hooks/exhaustive-deps
  return (
    <div className="dot-draw">
      <div className="dot-grid" role="group" aria-label="Your drawing">
        {now.flatMap((r, y) =>
          [...r].map((c, x) => (
            <button
              key={`${y}-${x}`}
              aria-label={`Row ${y + 1}, light ${x + 1}`}
              aria-pressed={c === "#"}
              onPointerDown={(e) => {
                if (e.button !== 0) return;
                e.preventDefault();
                const to = c === "#" ? "." : "#";
                setPaint(to);
                setNow(put(now, y, x, to));
              }}
              onPointerEnter={() => paint != null && setNow(put(now, y, x, paint))}
              // Without a pointer: the keyboard, a screen reader, voice control.
              onClick={(e) => e.detail === 0 && onChange(put(now, y, x, c === "#" ? "." : "#"))}
            />
          )),
        )}
      </div>
      <button className="btn ghost sm" onClick={() => onChange(rows.map(() => "........."))}>
        Clear
      </button>
    </div>
  );
}
