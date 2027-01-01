import { SettingsNav } from "./SettingsNav";
import { Retry } from "../ui/Retry";
import { openUrl } from "@tauri-apps/plugin-opener";
import { Bot, CalendarDays, Mail, Music, Timer } from "lucide-react";
import { Check, Minus, MoveDiagonal, Plus, RefreshCw, Trash2 } from "../ui/icons";
import { useEffect, useRef, useState, type ReactNode } from "react";
import { api, errText, type Account, type Unread } from "../lib/api";
import { AddAccount, CalendarLink } from "./AddAccount";
import { GoogleKeyGuide } from "./GoogleSignIn";
import { Feedback } from "./Feedback";
import { tourOpen } from "./tourstate";
import { GoogleG } from "../ui/GoogleG";
import { setupOpen } from "./EmailSetup";
import { useAsync, useEvent, useJsonSetting, usePoll, useSettings } from "../lib/hooks";
import { prettyHotkey } from "../notch/command";
import { ConnectClaude } from "../notch/panels/ai";
import { CODEX_TRUST, linkNote, useAgentApprove, useCodexApprove, useLinkApprove } from "../notch/panels/agents";
import { CitySearch } from "../notch/panels/system";
import { DotSection } from "./DotSection";
import { TICKER_KEYS, TICKER_LABELS, type TickerKey } from "../notch/ticker";
import { CLICK_OPEN_KEY, OVER_FULLSCREEN_KEY, SCALE_KEY, SCALE_MAX, SCALE_MIN, SCALE_STEP, WAVE_KEY, scaleOf, stepScale } from "../notch/look";
import { TRACKERS, panelId, toolId, useFeatures } from "../lib/features";
import { PANELS } from "../notch/panels";
import { TOOLS } from "../notch/tools";
import { listedHere } from "../notch/tools/types";
import { NotifApps } from "../ui/NotifApps";
import { NOTIF_TEXT_KEY, NOTIF_TWICE, NOTIF_WHY, useNotifs } from "../lib/notifs";
import { FONT_KEY, FONTS, ICON_STYLES, ICONS_KEY } from "../ui/look";
import { ShapeIcon, type Shapes } from "../ui/styled-icon";
import { Notice, Range, Seg, Spinner, Switch } from "../ui/controls";
import { CollectControl } from "../ui/collect";
import { collectState } from "../lib/collect";
import { useSignInAgain } from "../lib/signin";
import { apisOff } from "../lib/syncerror";
import { SHARE_HIDE_KEY } from "../lib/share";
import { REPO_URL } from "../lib/star";
import { IS_LINUX, IS_MAC, SECRET_STORE, THIS_COMPUTER } from "../lib/platform";
import { LYRICS_KEY, LYRICS_NOTE } from "../lib/lyrics";
import { CHIME_FLASH_KEY, CHIME_KEY, CHIME_SECS_KEY, CHIME_VOLUME_KEY, CHIMES, chimeOf, playChime, RING_OPTIONS, ringSecondsOf, volumeOf, type ChimeSetting } from "../lib/chime";

const ALERTS: { kind: string; label: string; hint: string }[] = [
  { kind: "media", label: "New track", hint: "The pill grows for a few seconds when the song changes" },
  { kind: "meeting", label: "Meetings", hint: "Five minutes before it starts" },
  { kind: "agent", label: "Coding agents", hint: "When an agent finishes its turn" },
  { kind: "agent-ask", label: "Agent needs you", hint: "When Claude Code asks for permission or waits on your answer" },
  { kind: "money", label: "Money", hint: "When money comes in" },
  { kind: "timer", label: "Timers", hint: "When a countdown or focus block ends" },
  { kind: "hydration", label: "Water", hint: "At the interval you set in Timers" },
  { kind: "news", label: "News", hint: "Breaking or cool stories from your own sources, if you turned News on" },
  { kind: "volume", label: "Volume", hint: "The pill shows the new volume for a moment when you change it" },
  // macOS doesn't tell apps when its own screen gets brighter or darker.
  ...(IS_MAC ? [] : [{ kind: "brightness", label: "Screen brightness", hint: "The same for a laptop's own screen" }]),
  { kind: "device", label: "Bluetooth battery", hint: "When headphones, a mouse or a keyboard connects, and once when it runs low" },
];

/** The groups, in page order: the list down the side jumps to each. */
const ALL_SECTIONS = ["Email accounts", "Notch", "Dot", "Look", "Command bar", "Features", "Alerts", "App notifications", "Claude Code", "Codex", "Other agents", "Weather", "Timers", "Water", "Privacy", "Clipboard", "Aru"] as const;
type Section = (typeof ALL_SECTIONS)[number];
/** Only Windows lets Aru read other apps' notifications. */
const SECTIONS = ALL_SECTIONS.filter((x) => x !== "App notifications" || !(IS_MAC || IS_LINUX));
const sectionId = (s: Section) => `set-${s.toLowerCase().replace(/ /g, "-")}`;

/** Which group the page is scrolled to: the last one whose top has passed. */
function sectionAt(page: HTMLElement): Section {
  // The last groups are too short to reach the top: at the end, it's the last.
  if (page.scrollTop > 0 && page.scrollTop + page.clientHeight >= page.scrollHeight - 2) return SECTIONS[SECTIONS.length - 1];
  const top = page.getBoundingClientRect().top + 60;
  return [...SECTIONS].reverse().find((s) => (document.getElementById(sectionId(s))?.getBoundingClientRect().top ?? Infinity) <= top) ?? SECTIONS[0];
}

export function SettingsView() {
  const page = useRef<HTMLDivElement>(null);
  const [at, setAt] = useState<Section>(SECTIONS[0]);
  // A click lights its own entry, even for a group too low to reach the top.
  const jumped = useRef(false);
  const jump = (to: Section) => {
    jumped.current = true;
    document.getElementById(sectionId(to))?.scrollIntoView({ block: "start" });
    setAt(to);
  };
  const { s, set } = useSettings();
  const readsClipboard = useFeatures().on("track.clipboard") && collectState(s["clipboard_history"], undefined, 0).kind === "on";
  const flag = (k: string, dflt = false) => (s[k] == null ? dflt : s[k] === "1");
  const toggle = (k: string) => (v: boolean) => void set(k, v ? "1" : "0");
  const [ticker, setTicker] = useJsonSetting<TickerKey[]>("ticker.items", [...TICKER_KEYS]);
  const autostart = useAsync(() => api.autostartGet(), []);
  const displays = useAsync(() => api.screensInfo(), []);
  const usage = useAsync(() => api.usage(), []);
  const approve = useAgentApprove();
  const codex = useCodexApprove();
  const copilot = useLinkApprove("copilot");
  const antigravity = useLinkApprove("antigravity");
  const opencode = useLinkApprove("opencode");
  const kilo = useLinkApprove("kilo");
  const [city, setCity] = useState(false);
  const [resizing, setResizing] = useState(false);
  const [telling, setTelling] = useState(false);
  const [tested, setTested] = useState(false);
  const [startErr, setStartErr] = useState<string | null>(null);
  let place = "";
  try {
    place = s["weather.place"] ? (JSON.parse(s["weather.place"]) as { name: string }).name : "";
  } catch {
    place = "";
  }

  return (
    <div className="settings">
      <header className="view-head">
        <h1>Settings</h1>
        <button className={`btn view-head-end ${resizing ? "on" : ""}`} aria-expanded={resizing} aria-controls="resize-bar" onClick={() => setResizing(!resizing)}>
          <MoveDiagonal aria-hidden />
          Resize
        </button>
      </header>
      {resizing && (
        <section className="resize-bar" id="resize-bar" aria-label="Resize the notch">
          <div className="grow">
            <div className="srow-l">Notch size</div>
            <div className="faint srow-h">Watch the notch at the top of the screen as you change it</div>
          </div>
          <SizeControl />
        </section>
      )}
      {telling && <Feedback onClose={() => setTelling(false)} />}
      <div className="settings-main">
      <SettingsNav page={page}>
        {SECTIONS.map((x) => (
          <button key={x} className={`acct ${at === x ? "on" : ""}`} aria-current={at === x ? "true" : undefined} onClick={() => jump(x)}>
            {x}
          </button>
        ))}
      </SettingsNav>
      <div
        className="settings-body"
        ref={page}
        onScroll={(e) => {
          if (jumped.current) jumped.current = false;
          else setAt(sectionAt(e.currentTarget));
        }}
      >
        <AccountsSection />

        <Group
          title="Notch"
          note={
            IS_MAC
              ? "The pill sits in the menu bar, beside the camera notch if your Mac has one. Drag it along the top edge to move it, or pick a spot here. Pinch, or hold Control and scroll, over it to resize."
              : "The notch sits off-centre by default so it can run beside another notch app. Drag the pill along the top edge to move it, or pick a spot here. Hold Ctrl and scroll over it to resize."
          }
        >
          <Row label="Position" hint="Where the pill hangs along the top edge">
            <Seg
              label="Notch position"
              value={s["notch.position"] || (IS_MAC ? "center" : "left")}
              onChange={(v) => void set("notch.position", v)}
              options={[
                { value: "left", label: "Left" },
                { value: "center", label: "Centre" },
                { value: "right", label: "Right" },
              ]}
            />
          </Row>
          <ScreenRow />
          <Row label="Size" hint={IS_MAC ? "Also: pinch, or hold Control and scroll, over the notch" : "Also: hold Ctrl (or Alt) and scroll over the notch"}>
            <SizeControl />
          </Row>
          <Row label="Open on click" hint="Hovering the pill makes it wiggle and glow; click it to open the board">
            <Switch on={s[CLICK_OPEN_KEY] === "1"} onChange={(v) => void set(CLICK_OPEN_KEY, v ? "1" : "0")} label="Open on click" />
          </Row>
          <Row label="Colour wave" hint="Rivers of colour flow round the inside of the notch's rim while you use it">
            <Switch on={s[WAVE_KEY] === "1"} onChange={(v) => void set(WAVE_KEY, v ? "1" : "0")} label="Colour wave" />
          </Row>
          {displays.data?.can_hide_key && <HideShortcut active={displays.data.hide_key_active} reload={displays.reload} />}
          {displays.data?.can_stay_over && (
            <Row label="Stay on top of full screen" hint="Keeps the small notch in sight over videos, games and presentations; click it to open the board. Off, it tucks away until you leave full screen">
              <Switch on={s[OVER_FULLSCREEN_KEY] === "1"} onChange={(v) => void set(OVER_FULLSCREEN_KEY, v ? "1" : "0")} label="Stay on top of full screen" />
            </Row>
          )}
          <Row wide label="Ticker" hint="What the pill cycles through when nothing else is happening">
            <div className="chips">
              {TICKER_KEYS.map((k) => {
                const on = ticker.includes(k);
                return (
                  <button key={k} className={`chip ${on ? "on" : ""}`} aria-pressed={on} onClick={() => void setTicker(on ? ticker.filter((x) => x !== k) : TICKER_KEYS.filter((x) => x === k || ticker.includes(x)))}>
                    {on && <Check aria-hidden />}
                    {TICKER_LABELS[k]}
                  </button>
                );
              })}
            </div>
          </Row>
          <Row label="Test it" hint="Sends a sample alert to the notch">
            <Act className="btn" run={() => api.notchTestAlert().then(() => setTested(true))}>
              {tested ? <Check /> : null} Send test alert
            </Act>
          </Row>
        </Group>

        <Group title="Dot">
          <DotSection Row={Row} />
        </Group>

        <LookSection />

        <CommandSection />

        <FeaturesSection />

        <Group title="Alerts" note="Which events may show on the pill.">
          {ALERTS.map((a) => (
            <Row key={a.kind} label={a.label} hint={a.hint}>
              <Switch on={flag(`alert.${a.kind}`, true)} onChange={toggle(`alert.${a.kind}`)} label={`${a.label} alerts`} />
            </Row>
          ))}
        </Group>

        {SECTIONS.includes("App notifications") && <NotificationsSection />}

        <Group title="Claude Code" note={`Aru gets your Claude limits from Claude Code itself, activity from its local logs, and live sessions from its own files. Connect it to answer Claude from the notch too, through small hooks that talk only to Aru. Nothing leaves ${THIS_COMPUTER}.`}>
          <Row label={usage.data?.claude_connected ? "Connected" : "Not connected"} hint={usage.data?.claude_connected ? `Plan: ${usage.data.claude_plan ?? "unknown"}` : "Adds a small status-line command and a few hooks to Claude Code's settings, after a backup, and a small add-on that tells Aru your limits. Your current status line is put back if you disconnect."}>
            {usage.data?.claude_connected ? (
              <Act className="btn ghost" run={() => api.claudeDisconnect().then(usage.reload)}>
                Disconnect
              </Act>
            ) : (
              <div className="stack-end">
                <ConnectClaude primary onDone={usage.reload} />
              </div>
            )}
          </Row>
          {usage.data?.claude_connected && (
            <>
              <Row
                label="Approve from the notch"
                hint={approve.err ?? "Answer Claude Code's permission requests, questions and plans on the notch. No answer in time, and it waits for you in the terminal. Aru Judge (experimental) in the Agents panel can suggest an answer."}
              >
                <Switch on={approve.on} onChange={(v) => approve.set(v)} label="Approve from the notch" />
              </Row>
              {approve.on && (
                <Row label="Wait for the notch" hint="How long a permission request waits for your click. Questions and plans wait at least 3 minutes.">
                  <Seg value={approve.hold} options={[{ value: 20, label: "20 s" }, { value: 45, label: "45 s" }, { value: 90, label: "90 s" }]} onChange={(h) => approve.set(true, h)} label="Wait for the notch" />
                </Row>
              )}
            </>
          )}
        </Group>

        <Group title="Codex" note={`Sessions show up by themselves, read from Codex's own files. Approving from the notch adds a few small hooks to Codex, which talk only to Aru on ${THIS_COMPUTER}.`}>
          <Row label="Approve Codex from the notch" hint={codex.err ?? (codex.on ? (codex.heard ? "Working. Codex asks in its own window if you don't answer in time." : CODEX_TRUST) : "Allow or Deny Codex's permission requests on the notch.")}>
            <Switch on={codex.on} onChange={codex.set} label="Approve Codex from the notch" />
          </Row>
        </Group>

        <Group title="Other agents" note={`Sessions show up by themselves, read from each app's own files. Approving from the notch adds one small file or hook to that app's folder, which talks only to Aru on ${THIS_COMPUTER}. Switching it off removes it.`}>
          <Row label="Approve Copilot from the notch" hint={copilot.err ?? (copilot.on ? `${linkNote("copilot")} Copilot asks in its own window if you don't answer in time.` : "Allow or Deny Copilot CLI's permission requests on the notch.")}>
            <Switch on={copilot.on} onChange={copilot.set} label="Approve Copilot from the notch" />
          </Row>
          <Row label="Approve Antigravity from the notch" hint={antigravity.err ?? (antigravity.on ? `${linkNote("antigravity")} Antigravity asks in its own window if you don't answer in time.` : "Allow or Deny the commands, tools and file changes Antigravity asks about on the notch.")}>
            <Switch on={antigravity.on} onChange={antigravity.set} label="Approve Antigravity from the notch" />
          </Row>
          <Row label="Approve OpenCode from the notch" hint={opencode.err ?? (opencode.on ? `${linkNote("opencode")} You can still answer in OpenCode instead.` : "Allow or Deny OpenCode's permission requests on the notch, and see when it has a question.")}>
            <Switch on={opencode.on} onChange={opencode.set} label="Approve OpenCode from the notch" />
          </Row>
          <Row label="Approve Kilo from the notch" hint={kilo.err ?? (kilo.on ? `${linkNote("kilo")} You can still answer in Kilo instead.` : "Allow or Deny Kilo's permission requests on the notch, and see when it has a question.")}>
            <Switch on={kilo.on} onChange={kilo.set} label="Approve Kilo from the notch" />
          </Row>
        </Group>

        <Group title="Weather">
          <Row label="City" hint={place || "Not set yet"}>
            {!city && (
              <button className="btn" onClick={() => setCity(true)}>
                Change city
              </button>
            )}
          </Row>
          {city && (
            <div className="row-full">
              <CitySearch onDone={() => setCity(false)} onCancel={() => setCity(false)} />
            </div>
          )}
          <Row label="Units">
            <Seg label="Temperature unit" value={s["weather.unit"] === "F" ? "F" : "C"} onChange={(v) => void set("weather.unit", v)} options={[{ value: "C", label: "°C" }, { value: "F", label: "°F" }]} />
          </Row>
        </Group>

        <TimerSoundSection />

        <Group title="Water">
          <Row label="Reminders" hint="A gentle pill alert to drink water">
            <Switch on={flag("hydration.on")} onChange={toggle("hydration.on")} label="Water reminders" />
          </Row>
          <Row label="Every">
            <Seg label="Reminder interval" value={Number(s["hydration.minutes"]) || 45} onChange={(v) => void set("hydration.minutes", String(v))} options={[15, 30, 45, 60, 90].map((m) => ({ value: m, label: `${m} min` }))} />
          </Row>
          <Row label="Daily goal">
            <Seg label="Glasses per day" value={Number(s["water.goal"]) || 8} onChange={(v) => void set("water.goal", String(v))} options={[6, 8, 10, 12].map((m) => ({ value: m, label: `${m} glasses` }))} />
          </Row>
        </Group>

        <Group title="Privacy">
          <Row label="What Aru sends where" hint="No Aru account, no telemetry. Your data stays on this computer; connected features talk straight to their own provider.">
            <button className="btn ghost" onClick={() => void openUrl(`${REPO_URL}/blob/main/PRIVACY.md`)}>
              Read the list
            </button>
          </Row>
          <Row label="Clipboard history" hint="Pause or turn off before copying something private. Pinned items are kept.">
            <CollectControl what="Clipboard history" modeKey="clipboard_history" pauseKey="clipboard_pause_until" bare />
          </Row>
          <Row label="Screen time" hint="Seconds per app per day, kept on this computer. Clear it in the Screen time panel.">
            <CollectControl what="Screen time" modeKey="screentime" pauseKey="screentime_pause_until" bare />
          </Row>
          <Row label="Song lyrics" hint={`${LYRICS_NOTE} Off until you turn it on.`}>
            <Switch on={s[LYRICS_KEY] === "1"} onChange={(v) => void set(LYRICS_KEY, v ? "1" : "0")} label="Song lyrics" />
          </Row>
          <ShareRow />
          <Row label="Images in email" hint="Remote images can tell a sender when you opened their email. Hidden until you click Show images, unless you choose Always.">
            <Seg
              label="Images in email"
              value={s["mail.images"] === "always" ? "always" : "ask"}
              onChange={(v) => void set("mail.images", v)}
              options={[
                { value: "ask", label: "Ask first" },
                { value: "always", label: "Always show" },
              ]}
            />
          </Row>
          {s["mail.images.senders"] && s["mail.images.senders"] !== "[]" && (
            <Row label="Trusted senders" hint="Senders whose images always show.">
              <button className="btn ghost" onClick={() => void set("mail.images.senders", "[]")}>
                Forget them
              </button>
            </Row>
          )}
        </Group>

        <Group title="Clipboard">
          <Row label="Clean copied links" hint={`Strips tracking like utm_source and fbclid as you copy${readsClipboard ? "" : ". Waits until Clipboard history is on"}`}>
            <Switch on={flag("clean_links")} onChange={toggle("clean_links")} label="Clean copied links" />
          </Row>
        </Group>

        <Group title="Aru">
          <Row label="Tour" hint="The short walkthrough of the notch and this window">
            <button className="btn" onClick={() => tourOpen.set(true)}>
              Show the tour again
            </button>
          </Row>
          <Row label={IS_MAC || IS_LINUX ? "Open at login" : "Start with Windows"} hint={IS_MAC ? "The notch is there after you log in. Move Aru to Applications first." : IS_LINUX ? "The notch is there after you log in. On i3, bspwm, Sway or Hyprland, start Aru from their config instead." : "The notch is there after you sign in"}>
            {startErr && <span className="err">{startErr}</span>}
            {autostart.data == null ? <Spinner /> : <Switch on={autostart.data} onChange={(v) => void api.autostartSet(v).then(() => (setStartErr(null), autostart.set(v)), (e) => setStartErr(errText(e)))} label={IS_MAC || IS_LINUX ? "Open at login" : "Start with Windows"} />}
          </Row>
          <Row label="Something wrong? Tell us" hint="A bug, or something you wish Aru did. You see it all before it’s sent.">
            <button className="btn" onClick={() => setTelling(true)}>
              Tell us
            </button>
          </Row>
          <Row label="Aru on GitHub" hint="Free and open source. A star helps other people find it.">
            <button className="btn" onClick={() => void openUrl(REPO_URL)}>
              Star Aru
            </button>
          </Row>
          <Row label="Quit" hint="Closes the notch and stops background checks.">
            <button className="btn danger" onClick={() => void api.quit()}>
              Quit Aru
            </button>
          </Row>
        </Group>
      </div>
      </div>
    </div>
  );
}

const HOTKEYS = ["auto", "alt+space", "ctrl+space", "ctrl+alt+space", "off"];

/** Makes the notch bigger or smaller; it changes on screen straight away. */
function SizeControl() {
  const { s, set } = useSettings();
  const size = scaleOf(s[SCALE_KEY]);
  const save = (pct: number) => void set(SCALE_KEY, String(pct / 100));
  return (
    <div className="row size-control">
      <button className="icon-btn" aria-label="Smaller notch" disabled={size <= SCALE_MIN} onClick={() => save(stepScale(size, -1))}>
        <Minus />
      </button>
      <Range label="Notch size" min={SCALE_MIN} max={SCALE_MAX} step={SCALE_STEP} value={size} onChange={save} />
      <button className="icon-btn" aria-label="Bigger notch" disabled={size >= SCALE_MAX} onClick={() => save(stepScale(size, 1))}>
        <Plus />
      </button>
      <span className="num faint">{size}%</span>
      <button className="btn ghost sm" aria-label="Reset the notch to 100%" disabled={size === 100} onClick={() => save(100)}>
        Reset
      </button>
    </div>
  );
}

function HideShortcut({ active, reload }: { active: boolean; reload: () => void }) {
  const { s } = useSettings();
  const key = s["notch.hide_key"] || "off";
  const [error, setError] = useState("");
  const choose = async (value: string) => {
    setError("");
    try {
      await api.notchShortcut(value);
      reload();
    } catch (e) {
      setError(errText(e));
    }
  };
  const warning = error || (key !== "off" && !active && "That shortcut is already taken. Pick another.");
  return (
    <Row wide label="Show or hide the notch" hint={warning ? <span role="alert">{warning}</span> : "Press again or reopen Aru to bring it back. Alerts still arrive in Aru."}>
      <Seg
        label="Show or hide the notch"
        value={key}
        onChange={(value) => void choose(value)}
        options={["off", "ctrl+alt+n", "ctrl+shift+h", "alt+shift+n"].map((value) => ({ value, label: value === "off" ? "Off" : prettyHotkey(value) }))}
      />
    </Row>
  );
}

/** Which screen the notch hangs on; only worth showing with a choice to make. */
function ScreenRow() {
  const { s, set } = useSettings();
  // Asked again while Settings is open: screens come and go.
  const info = usePoll(() => api.screensInfo(), 4000).data;
  const saved = s["notch.screen"] || "";
  if (!info || (info.screens.length < 2 && !saved)) return null;
  const gone = saved && saved !== "mouse" && !info.screens.some((x) => x.id === saved);
  const pick = (id: string) => {
    void set("notch.screen.name", info.screens.find((x) => x.id === id)?.name ?? "");
    void set("notch.screen", id);
  };
  return (
    <Row
      label="Screen"
      hint={
        gone
          ? "That screen isn't connected, so the notch is on the main one until it's back"
          : saved === "mouse"
            ? "The notch moves to whichever screen you're using"
            : "You can also drag the pill onto another screen. If that screen is unplugged, the notch waits on the main one."
      }
    >
      <select className="field" style={{ width: 240 }} value={saved} onChange={(e) => pick(e.target.value)} aria-label="Screen for the notch">
        <option value="">Main screen</option>
        {(info.follow_mouse || saved === "mouse") && <option value="mouse">Follow the mouse</option>}
        {info.screens.map((x) => (
          <option key={x.id} value={x.id}>
            {x.name}
            {x.main ? " (main now)" : ""}
          </option>
        ))}
        {gone && <option value={saved}>{s["notch.screen.name"] || "Another screen"} (not connected)</option>}
      </select>
    </Row>
  );
}

/** Aru in screen sharing: shown, unless you ask for it to be hidden. */
function ShareRow() {
  const { s, set } = useSettings();
  const info = useAsync(() => api.screensInfo(), []).data;
  if (!info || IS_LINUX) return null;
  if (!info.can_hide)
    return <Row label="Screen sharing" hint={`People you share your screen with can see Aru. ${IS_MAC ? "From macOS 15, apps can't keep a window out of it." : "Hiding it needs Windows 10 version 2004 or later."}`} />;
  return (
    <Row label="Screen sharing" hint="Whether people see the notch and Aru's window when you share or record your screen. Hidden, they're missing from your own screenshots too.">
      <Seg
        label="Aru in screen sharing"
        value={s[SHARE_HIDE_KEY] === "1" ? "1" : "0"}
        onChange={(v) => void set(SHARE_HIDE_KEY, v)}
        options={[
          { value: "0", label: "Show Aru" },
          { value: "1", label: "Hide Aru" },
        ]}
      />
    </Row>
  );
}

/** Font and icons, for the notch and this window. Each choice is drawn in itself. */
function LookSection() {
  const { s, set } = useSettings();
  const font = FONTS.find((f) => f.value === s[FONT_KEY])?.value ?? "";
  const icons = ICON_STYLES.find((x) => x.value === s[ICONS_KEY])?.value ?? "";
  return (
    <Group title="Look" note="The font and icons of the notch and this window. They change as you pick.">
      <Row wide label="Font" hint="The dotted numbers on the notch stay as they are">
        <div className="looks" role="group" aria-label="Font">
          {FONTS.map((f) => (
            <button key={f.value} className={`look font-${f.value || "own"}`} aria-pressed={f.value === font} onClick={() => void set(FONT_KEY, f.value)}>
              <span className="look-aa" aria-hidden>
                Aa 123
              </span>
              <span className="look-name">{f.label}</span>
              <span className="faint look-hint">{f.hint}</span>
            </button>
          ))}
        </div>
      </Row>
      <Row wide label="Icons">
        <div className="looks" role="group" aria-label="Icons">
          {ICON_STYLES.map((x) => (
            <button key={x.value} className="look" aria-pressed={x.value === icons} onClick={() => void set(ICONS_KEY, x.value)}>
              <IconSample load={x.load} />
              <span className="look-name">{x.label}</span>
            </button>
          ))}
        </div>
      </Row>
    </Group>
  );
}

const SAMPLE = ["Mail", "CalendarDays", "Music", "Bot", "Timer"];
const OWN_SAMPLE = [Mail, CalendarDays, Music, Bot, Timer];
function IconSample({ load }: { load?: () => Promise<{ default: Shapes }> }) {
  const [shapes, setShapes] = useState<Shapes | null>(null);
  useEffect(() => {
    let on = true;
    load?.().then((m) => on && setShapes(m.default), () => {});
    return () => void (on = false);
  }, [load]);
  return (
    <span className="look-icons" aria-hidden>
      {load ? shapes && SAMPLE.map((n) => <ShapeIcon key={n} shapes={shapes} name={n} />) : OWN_SAMPLE.map((I, i) => <I key={i} />)}
    </span>
  );
}

function CommandSection() {
  const { s, set } = useSettings();
  const status = useAsync(() => api.commandStatus(), []);
  const [copied, setCopied] = useState(false);
  const hotkey = s["command.hotkey"] || "auto";
  const active = status.data?.hotkey === hotkey ? status.data.active : undefined;
  const bind = hotkey === "off" ? null : status.data?.bind;
  return (
    <Group title="Command bar" note="One search box for your apps, sums, timers, panels, quick actions, snippets, notes, clipboard and emoji. It opens from the search button on the notch, or with a shortcut from anywhere.">
      <Row
        label="Shortcut"
        hint={
          hotkey === "off"
            ? "Off. Use the search button on the notch."
            : active
              ? `Press ${prettyHotkey(active)} anywhere${hotkey === "auto" && active !== "alt+space" ? ` (${prettyHotkey("alt+space")} belongs to another app here)` : ""}`
              : bind
                ? "Your desktop lets only you set shortcuts. In its settings or config, have a key run the command below."
                : active === null
                ? `Another app already uses that shortcut (${IS_MAC ? "ChatGPT and Raycast" : IS_LINUX ? "the window menu and launchers like Ulauncher" : "ChatGPT and PowerToys Run"} take ${prettyHotkey("alt+space")}). Pick another.`
                : " "
        }
      >
        <Seg
          label="Command bar shortcut"
          value={hotkey}
          onChange={(v) => void set("command.hotkey", v).then(() => window.setTimeout(() => void status.reload(), 300))}
          options={HOTKEYS.map((h) => ({ value: h, label: h === "off" ? "Off" : h === "auto" ? "Automatic" : prettyHotkey(h) }))}
        />
      </Row>
      {bind && (
        <Row label="Command for the key" hint={<code>{bind}</code>}>
          <button className="btn" onClick={() => void api.clipCopy(bind).then(() => setCopied(true), () => {})}>
            {copied ? "Copied" : "Copy"}
          </button>
        </Row>
      )}
      <Row label="Web search" hint="Enter on anything that isn't an app or command searches here. Type yt, gh, g or p first to pick another.">
        <Seg
          label="Web search engine"
          value={s["command.engine"] || "google"}
          onChange={(v) => void set("command.engine", v)}
          options={[
            { value: "google", label: "Google" },
            { value: "ddg", label: "DuckDuckGo" },
            { value: "perplexity", label: "Perplexity" },
          ]}
        />
      </Row>
    </Group>
  );
}

function NotificationsSection() {
  const { s, set } = useSettings();
  const { st, err, run } = useNotifs();
  return (
    <Group title="App notifications" note="When an app like WhatsApp or Discord sends you a notification, see it on the notch too. It stays quiet while Do not disturb is on, and waits while an app is full screen. Your messages stay on this computer and are never saved by Aru.">
      <Row label="Show app notifications on the notch" hint={err ?? (st && NOTIF_WHY[st.support]) ?? (st?.on ? NOTIF_TWICE : "Point at the notch to read the ones you missed")}>
        {!st ? !err && <Spinner /> : (st.on || st.support !== "old") && <Switch on={st.on} onChange={(v) => run(api.notifsSetOn(v))} label="Show app notifications on the notch" />}
      </Row>
      {st?.on && (
        <>
          <Row label="Show the message" hint="Switch this off to see only the app's name when one pops up, for example when others can see your screen. You can still read it in the App notifications panel.">
            <Switch on={s[NOTIF_TEXT_KEY] !== "0"} onChange={(v) => void set(NOTIF_TEXT_KEY, v ? "1" : "0")} label="Show the message" />
          </Row>
          <Row wide label="Apps" hint="Click an app to show or hide its notifications. New apps show until you hide them. Windows' own notices don't.">
            <NotifApps apps={st.apps} run={run} />
          </Row>
        </>
      )}
    </Group>
  );
}

function TimerSoundSection() {
  const { s, set } = useSettings();
  const sound = chimeOf(s[CHIME_KEY]);
  const vol = volumeOf(s[CHIME_VOLUME_KEY]);
  const [v, setV] = useState<number | null>(null);
  const shown = v ?? Math.round(vol * 100);
  const play = (id: ChimeSetting, at = vol) => id !== "off" && playChime(id, at);
  return (
    <Group title="Timers" note="What happens when a countdown or a focus block ends. The sounds are made by Aru itself: nothing to download.">
      <Row label="Sound" hint="Pick one to hear it">
        <Seg<ChimeSetting>
          label="Timer sound"
          value={sound}
          onChange={(id) => {
            void set(CHIME_KEY, id);
            play(id);
          }}
          options={[...CHIMES.map((c) => ({ value: c.id as ChimeSetting, label: c.name })), { value: "off", label: "Off" }]}
        />
      </Row>
      {sound !== "off" && (
        <Row label="Volume">
          <div className="row">
            <Range
              label="Timer sound volume"
              min={10}
              max={100}
              value={shown}
              onChange={setV}
              onCommit={(n) => {
                setV(null);
                void set(CHIME_VOLUME_KEY, String(n / 100));
                play(sound, n / 100);
              }}
            />
            <span className="num faint">{shown}%</span>
          </div>
        </Row>
      )}
      <Row label="Ring for" hint="Looking at the notch stops it sooner">
        <Seg label="Ring for" value={ringSecondsOf(s[CHIME_SECS_KEY])} onChange={(n) => void set(CHIME_SECS_KEY, String(n))} options={RING_OPTIONS.map((n) => ({ value: n as number, label: `${n} s` }))} />
      </Row>
      <Row label="Flash the notch" hint="The notch swings and glows while it rings">
        <Switch on={s[CHIME_FLASH_KEY] !== "0"} onChange={(on) => void set(CHIME_FLASH_KEY, on ? "1" : "0")} label="Flash the notch" />
      </Row>
    </Group>
  );
}

function Group({ title, note, children }: { title: Section; note?: string; children: ReactNode }) {
  return (
    <section className="group" id={sectionId(title)}>
      <div className="group-h">
        <h2>{title}</h2>
        {note && <p className="muted">{note}</p>}
      </div>
      <div className="group-rows">{children}</div>
    </section>
  );
}

/** `wide` puts the control under its label, across the row. */
function Row({ label, hint, wide, children }: { label: ReactNode; hint?: ReactNode; wide?: boolean; children?: ReactNode }) {
  return (
    <div className={`srow ${wide ? "wide" : ""}`}>
      <div className="grow">
        <div className="srow-l">{label}</div>
        {hint && <div className="faint srow-h">{hint}</div>}
      </div>
      {children}
    </div>
  );
}

// ----------------------------------------------------------------- accounts

function AccountsSection() {
  const accounts = useAsync(() => api.accounts(), []);
  useEvent("accounts:changed", () => void accounts.reload());
  const { s, set } = useSettings();
  // Only for "Turn on Gmail" below: a failed check just leaves the button out.
  const unread = useAsync(() => api.mailUnread(), []);
  useEvent<Unread[]>("mail:unread", (u) => unread.set(u));
  const [err, setErr] = useState<string | null>(null);
  const [adding, setAdding] = useState<boolean | "google">(false);
  const [editing, setEditing] = useState(false);

  const signIn = useSignInAgain(() => void accounts.reload(), setErr);
  const list = accounts.data ?? [];
  // Same choice the sync makes: the chosen account if it still exists, else the default one.
  const moneyAcct = list.find((a) => a.email === s["money.account"])?.email ?? list.find((a) => a.calendar_default)?.email ?? list[0]?.email;
  // Open while there's no account. It stays open when the first one arrives,
  // because the calendar or Google's last step may still follow.
  const none = accounts.data !== undefined && list.length === 0;
  useEffect(() => {
    if (none) setAdding((open) => open || true);
  }, [none]);
  const showForm = adding || none;

  return (
    <Group title="Email accounts" note={`Mail, Calendar and the money ledger come from here. Passwords and calendar links stay in ${SECRET_STORE} on ${THIS_COMPUTER}.`}>
      <Retry label="email settings" sources={[accounts]} />
      {list.map((a: Account) => (
        <div key={a.email} className="srow acct-row">
          <span className="acct-dot" style={{ background: a.color }} aria-hidden />
          <div className="grow">
            <div className="srow-l truncate">{a.email}</div>
            <div className="faint srow-h">
              {a.needs_auth ? (
                <span className="err">Google signed this account out. Sign in again to keep it syncing.</span>
              ) : (
                [
                  a.kind === "google" ? "Google sign-in" : a.has_calendar ? "Mail and calendar" : "Mail only",
                  a.calendar_default && "Default calendar",
                  a.email === moneyAcct && "Money is read from this inbox",
                ]
                  .filter(Boolean)
                  .join(" · ")
              )}
            </div>
          </div>
          {a.needs_auth && (
            <button className="btn primary sm" onClick={() => signIn.start(a.email)}>
              {signIn.waiting === a.email ? <Spinner size={14} /> : <RefreshCw />} {signIn.waiting === a.email ? "Open Google again" : "Sign in again"}
            </button>
          )}
          {a.kind === "google" && !a.needs_auth && apisOff(unread.data?.find((u) => u.account === a.email)?.error) && (
            <Act className="btn primary sm" run={() => api.googleApisOff(a.email).then((url) => (url ? openUrl(url) : undefined))}>
              Turn on Gmail
            </Act>
          )}
          {a.kind === "imap" && <CalendarLink email={a.email} has={a.has_calendar} onDone={() => void accounts.reload()} />}
          {!a.calendar_default && (a.kind === "google" || a.has_calendar) && (
            <button className="btn ghost sm" onClick={() => void set("calendar.default", a.email).then(accounts.reload)}>
              Make default calendar
            </button>
          )}
          {a.email !== moneyAcct && (
            <button className="btn ghost sm" onClick={() => void set("money.account", a.email)}>
              Read money here
            </button>
          )}
          <RemoveButton email={a.email} onRemoved={() => void accounts.reload()} />
        </div>
      ))}
      {showForm ? (
        <AddAccount
          key={String(adding === "google")}
          google={adding === "google"}
          onAdded={() => {
            setAdding(false);
            void accounts.reload();
          }}
          onCancel={list.length ? () => setAdding(false) : undefined}
        />
      ) : (
        <div className="srow">
          <button className="btn primary" onClick={() => setAdding("google")}>
            <GoogleG /> Sign in with Google
          </button>
          <button className="btn" onClick={() => setAdding(true)}>
            <Plus /> Add other email
          </button>
        </div>
      )}
      <div className="srow">
        <span className="faint grow">Prefer it in a bigger window?</span>
        <button className="btn ghost sm" onClick={() => setupOpen.set(true)}>
          Open the setup guide
        </button>
      </div>
      <details className="add-advanced">
        <summary className="faint">Use one Google key for every account (advanced)</summary>
        <p className="faint srow-h">Sign in with Google makes a small key for each account by itself. If you'd rather make one key in your own Google Cloud project and use it for several accounts, this walks you through it.</p>
        {editing ? (
          <>
            <GoogleKeyGuide
              email={list.find((a) => a.kind === "google")?.email ?? ""}
              onSaved={() => {
                setEditing(false);
                setAdding("google");
              }}
            />
            <button className="btn ghost sm" onClick={() => setEditing(false)}>
              Cancel
            </button>
          </>
        ) : (
          <div className="srow">
            <button className="btn ghost sm" onClick={() => setEditing(true)}>
              Make or change my key
            </button>
          </div>
        )}
      </details>
      {err && <Notice>{err}</Notice>}
    </Group>
  );
}

/** A button that waits for its action and says why if it fails. */
function Act({ className, run, children }: { className: string; run: () => Promise<unknown>; children: ReactNode }) {
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState<string | null>(null);
  const go = async () => {
    setBusy(true);
    setErr(null);
    try {
      await run();
    } catch (e) {
      setErr(errText(e));
    } finally {
      setBusy(false);
    }
  };
  return (
    <>
      {err && <span className="err">{err}</span>}
      <button className={className} disabled={busy} onClick={() => void go()}>
        {children}
      </button>
    </>
  );
}

function RemoveButton({ email, onRemoved }: { email: string; onRemoved: () => void }) {
  const [sure, setSure] = useState(false);
  if (!sure)
    return (
      <button className="icon-btn" aria-label={`Remove ${email}`} title="Remove" onClick={() => setSure(true)}>
        <Trash2 />
      </button>
    );
  return (
    <span className="row">
      <span className="muted">Its entries in Money go too.</span>
      <Act className="btn danger sm" run={() => api.accountRemove(email).then(onRemoved)}>
        Remove
      </Act>
      <button className="btn ghost sm" onClick={() => setSure(false)}>
        Keep
      </button>
    </span>
  );
}

/** Every tracker, panel and tool, on unless switched off here. One saved
 *  list (features.off), so restarts and updates keep these choices. */
function FeaturesSection() {
  const f = useFeatures();
  const { s, set } = useSettings();
  const panels = PANELS.filter((p) => p.id !== "home");
  const tools = TOOLS.filter(listedHere);
  const chips = (items: { id: string; title: string }[], idOf: (id: string) => string, on: (id: string) => boolean, what: string) => (
    <div className="chips">
      {items.map((x) => {
        const isOn = on(x.id);
        return (
          <button key={x.id} className={`chip ${isOn ? "on" : ""}`} aria-pressed={isOn} aria-label={`${x.title} ${what}`} onClick={() => f.setOn(idOf(x.id), !isOn)}>
            {isOn && <Check aria-hidden />}
            {x.title}
          </button>
        );
      })}
    </div>
  );
  return (
    <Group
      title="Features"
      note="Everything is on. Switch off what you don't use: a tracker stops running, and a panel or tool disappears from the notch and the command bar. Your choices stay through restarts and updates."
    >
      {TRACKERS.map((t) => (
        <Row key={t.id} label={t.label} hint={t.hint}>
          <Switch
            on={f.on(t.id) && !(t.mode && collectState(s[t.mode], undefined, 0).kind === "off")}
            onChange={(v) => {
              if (v && t.mode) void set(t.mode, "on");
              f.setOn(t.id, v);
            }}
            label={t.label}
          />
        </Row>
      ))}
      <Row wide label="Panels" hint="Untick one to hide it from the dock, Apps and the command bar">
        {chips(panels, panelId, f.panelOn, "panel")}
      </Row>
      <Row wide label="Tools" hint="Untick one to hide it from the Tools panel, Home and the command bar">
        {chips(tools.map((t) => ({ id: t.id, title: t.name })), toolId, f.toolOn, "tool")}
      </Row>
    </Group>
  );
}

