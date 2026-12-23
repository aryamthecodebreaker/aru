import {
  Building2,
  CloudRain,
  Coffee,
  Flame,
  Headphones,
  Mic,
  MicOff,
  Music,
  Pause,
  Play,
  SkipBack,
  SkipForward,
  Square,
  Trees,
  Volume2,
  VolumeX,
  Waves,
  Wind,
  type LucideIcon,
} from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { api, errText, type Mixer } from "../../lib/api";
import { clock } from "../../lib/format";
import { useNow, useSettings } from "../../lib/hooks";
import { Notice, Range, Seg, Spinner, Switch } from "../../ui/controls";
import { Led } from "../../ui/Led";
import { useNotch } from "../data";
import { fadeOutIn, setVolume, soundState, SOUNDS, toggleSound, type SoundId } from "../sounds";
import { IS_LINUX, IS_MAC } from "../../lib/platform";

// ------------------------------------------------------------------ now playing

export function MediaPanel() {
  const { media, controlMedia } = useNotch();
  const { s, set } = useSettings();
  const now = useNow(1000);
  const [controlError, setControlError] = useState<string | null>(null);
  const control = (action: "prev" | "toggle" | "next") => {
    setControlError(null);
    void controlMedia(action).catch((e) => setControlError(errText(e)));
  };
  // Windows reports the position only now and then; count forward locally.
  const [anchor, setAnchor] = useState<{ pos: number; at: number } | null>(null);
  const reported = media?.position_s ?? null;
  const title = media?.title;
  const playing = !!media?.playing;
  const was = useRef({ reported, title, playing });
  useEffect(() => {
    const before = was.current;
    was.current = { reported, title, playing };
    const at = Date.now();
    setAnchor((a) => {
      if (reported == null) return null;
      // Paused or resumed with no new position: stop (or go on) from here.
      if (a && before.reported === reported && before.title === title) return { pos: a.pos + (before.playing ? (at - a.at) / 1000 : 0), at };
      return { pos: reported, at };
    });
  }, [reported, title, playing]);
  const pos = anchor ? Math.min(media?.duration_s ?? Infinity, anchor.pos + (media?.playing ? Math.max(0, now - anchor.at) / 1000 : 0)) : null;
  const alerts = s["alert.media"] !== "0";

  if (!media?.title) {
    return (
      <div className="empty">
        <Music width={28} height={28} className="faint" />
        <h3>Nothing playing</h3>
        <p>
          {IS_MAC
            ? "Play something in Spotify or Apple Music. The first time, macOS asks whether Aru may see what's playing: allow it."
            : IS_LINUX
              ? "Start a song or video in Spotify, a browser or any media app. Aru follows every player that shows in your desktop's media controls (MPRIS)."
              : "Start a song or video in Spotify, a browser or any media app. Aru follows whatever Windows shows in its media controls."}
        </p>
      </div>
    );
  }
  const dur = media.duration_s ?? 0;
  return (
    <div className="np">
      {media.art ? <img className="np-art" src={media.art} alt={`Cover of ${media.album || media.title}`} /> : <div className="np-art art-blank"><Music /></div>}
      <div className="np-main">
        <Led text={media.title} dot={4} label={media.title} />
        <p className="np-artist truncate">{media.artist || "Unknown artist"}</p>
        <p className="faint truncate">{[media.album, media.app].filter(Boolean).join(" · ")}</p>
        {pos != null && dur > 0 && (
          <div className="np-progress">
            <span className="num">{clock(pos * 1000)}</span>
            <div className="np-bar" role="progressbar" aria-valuenow={Math.round(pos)} aria-valuemax={Math.round(dur)} aria-label="Track position">
              <i style={{ width: `${(pos / dur) * 100}%` }} />
            </div>
            <span className="num">{clock(dur * 1000)}</span>
          </div>
        )}
        <div className="np-controls">
          <button className="icon-btn lg" aria-label="Previous" onClick={() => control("prev")}>
            <SkipBack />
          </button>
          <button className="np-play" aria-label={media.playing ? "Pause" : "Play"} onClick={() => control("toggle")}>
            {media.playing ? <Pause /> : <Play />}
          </button>
          <button className="icon-btn lg" aria-label="Next" onClick={() => control("next")}>
            <SkipForward />
          </button>
        </div>
        {controlError && <Notice>{controlError}</Notice>}
        <label className="row np-alerts">
          <Switch on={alerts} onChange={(v) => void set("alert.media", v ? "1" : "0")} label="Show new tracks on the notch" />
          <span className="muted">Pop up new tracks on the notch</span>
        </label>
      </div>
    </div>
  );
}

// ------------------------------------------------------------------- volume

/** Leave the sliders alone this long after the last change. */
const HOLD_MS = 1500;

export function VolumePanel() {
  const [m, setM] = useState<Mixer | null>(null);
  const [err, setErr] = useState<string | null>(null);
  const touched = useRef(0);
  const load = (stillWanted = () => true) =>
    api
      .mixer()
      .then((x) => {
        if (!stillWanted()) return;
        setM(x);
        setErr(null);
      })
      .catch((e) => setErr(errText(e)));
  // Keep up with volume keys and new apps, but never pull a slider that's
  // being dragged back to a reading from before the drag.
  const poll = () => {
    const asked = Date.now();
    if (asked - touched.current >= HOLD_MS) void load(() => touched.current < asked);
  };
  useEffect(() => {
    void load();
    const id = window.setInterval(poll, 2000);
    return () => window.clearInterval(id);
  }, []);
  const act = (p: Promise<void>) => {
    touched.current = Date.now();
    return p.catch(async (e) => {
      // The slider and mute controls update optimistically. Restore the device state on failure.
      await load();
      setErr(errText(e));
    });
  };

  if (!m) return err ? <div className="empty"><p>{err}</p></div> : <div className="empty"><Spinner /></div>;
  return (
    <div className="vol">
      <div className="bay vol-master">
        <div className="row">
          <h2 className="bay-h grow">Speakers</h2>
          <Led text={m.muted ? "MUTED" : `${Math.round(m.volume * 100)}%`} dot={2.6} className="vol-led" />
        </div>
        <div className="row">
          <button className={`icon-btn ${m.muted ? "on" : ""}`} aria-label={m.muted ? "Unmute speakers" : "Mute speakers"} onClick={() => {
            setM({ ...m, muted: !m.muted });
            void act(api.setMasterMute(!m.muted));
          }}>
            {m.muted ? <VolumeX /> : <Volume2 />}
          </button>
          <Range
            label="Speaker volume"
            value={Math.round(m.volume * 100)}
            onChange={(v) => {
              setM({ ...m, volume: v / 100 });
              void act(api.setMaster(v / 100));
            }}
          />
        </div>
        {m.mic_muted != null && (
          <div className="row vol-mic">
            <button className={`btn sm ${m.mic_muted ? "danger" : ""}`} onClick={() => {
              setM({ ...m, mic_muted: !m.mic_muted });
              void act(api.setMicMute(!m.mic_muted));
            }}>
              {m.mic_muted ? <MicOff /> : <Mic />}
              {m.mic_muted ? "Microphone muted" : "Microphone on"}
            </button>
          </div>
        )}
        {err && <Notice>{err}</Notice>}
      </div>
      {IS_MAC ? (
        <p className="muted">macOS sets one volume for every app, so there is no per-app list here.</p>
      ) : (
      <div className="vol-apps">
        <h2 className="bay-h">
          Apps
          {m.apps.some((a) => a.active) && <span className="faint"> · {m.apps.filter((a) => a.active).length} playing</span>}
        </h2>
        {m.apps.length === 0 && <p className="muted">No app is using sound right now.</p>}
        <ul className="list">
          {m.apps.map((a) => (
            <li key={a.pid} className={`vol-app ${a.muted ? "muted-app" : ""}`}>
              <span className={`dot ${a.active ? "live" : ""}`} role="img" aria-label={a.active ? "Playing" : "Idle"} />
              <span className="truncate vol-name">{a.name}</span>
              <button className={`icon-btn ${a.muted ? "on" : ""}`} aria-label={`${a.muted ? "Unmute" : "Mute"} ${a.name}`} onClick={() => {
                setM({ ...m, apps: m.apps.map((x) => (x.pid === a.pid ? { ...x, muted: !a.muted } : x)) });
                void act(api.setAppMute(a.pid, !a.muted));
              }}>
                {a.muted ? <VolumeX /> : <Volume2 />}
              </button>
              <Range
                label={`${a.name} volume`}
                value={Math.round(a.volume * 100)}
                onChange={(v) => {
                  setM({ ...m, apps: m.apps.map((x) => (x.pid === a.pid ? { ...x, volume: v / 100 } : x)) });
                  void act(api.setAppVolume(a.pid, v / 100));
                }}
              />
              <span className="num faint vol-pct">{a.muted ? "Muted" : `${Math.round(a.volume * 100)}%`}</span>
            </li>
          ))}
        </ul>
      </div>
      )}
    </div>
  );
}

// ------------------------------------------------------------------- sounds

const SOUND_ICON: Record<SoundId, LucideIcon> = {
  rain: CloudRain,
  forest: Trees,
  cafe: Coffee,
  office: Building2,
  lofi: Headphones,
  fireworks: Flame,
  whispers: Wind,
  waves: Waves,
};

export function SoundsPanel() {
  const st = soundState.use();
  const now = useNow(15_000);
  return (
    <div className="sounds">
      <div className="sound-grid">
        {SOUNDS.map((x) => {
          const Icon = SOUND_ICON[x.id];
          const on = st.on.includes(x.id);
          return (
            <button key={x.id} className={`sound ${on ? "on" : ""}`} aria-pressed={on} onClick={() => toggleSound(x.id)}>
              <Icon />
              <strong>{x.name}</strong>
              <span>{x.note}</span>
            </button>
          );
        })}
      </div>
      <div className="row sound-bar">
        <button className="btn sm" disabled={!st.on.length} onClick={() => [...st.on].forEach(toggleSound)}>
          <Square /> Stop all
        </button>
        <Volume2 className="faint" width={16} />
        <Range label="Sounds volume" value={Math.round(st.volume * 100)} onChange={(v) => setVolume(v / 100)} />
        <span className="num muted">{Math.round(st.volume * 100)}%</span>
        <span className="grow" />
        <span className="muted">Fade out</span>
        <Seg
          label="Fade out after"
          value={st.fadeMinutes}
          onChange={fadeOutIn}
          options={[
            { value: 0, label: "Off" },
            { value: 15, label: "15 min" },
            { value: 30, label: "30 min" },
            { value: 60, label: "60 min" },
          ]}
        />
      </div>
      <p className="faint">
        Made live by Aru, not recordings. Mix as many as you like.
        {st.fadeAt && ` Fading out in ${Math.max(1, Math.round((st.fadeAt - now) / 60_000))} min.`}
      </p>
    </div>
  );
}
