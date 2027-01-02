import {
  Activity,
  BellRing,
  Bot,
  CalendarDays,
  ClipboardList,
  Cloud,
  CloudSun,
  Cpu,
  Download,
  Gauge,
  Headphones,
  Hourglass,
  House,
  ImageUp,
  IndianRupee,
  Link,
  Mail,
  MessageSquareText,
  Newspaper,
  Music,
  PackageOpen,
  PenLine,
  Pipette,
  SlidersHorizontal,
  Smile,
  StickyNote,
  TextCursorInput,
  Ticket,
  Type,
  Timer,
  Volume2,
  Wrench,
  type IconType,
} from "../../ui/icons";
import type { FC } from "react";
import { AgentsPanel } from "./agents";
import { AiPanel } from "./ai";
import { CalendarPanel, MailPanel, MoneyPanel } from "./google";
import { HomePanel } from "./home";
import { NewsPanel } from "./news";
import { NotifsPanel } from "./notifs";
import { MediaPanel, SoundsPanel, VolumePanel } from "./media";
import { RunningPanel } from "./running";
import { ControlsPanel, DownloadsPanel, ScreenTimePanel, StatsPanel, WeatherPanel } from "./system";
import { TicketPanel } from "./ticket";
import { TimersPanel } from "./timers";
import { ClipboardPanel, ColorPanel, ConverterPanel, EmojiPanel, FontPanel, LinksPanel, ShelfPanel } from "./tools";
import { MessagePanel, NotesPanel, ScratchpadPanel, SnippetsPanel } from "./write";
import { IS_LINUX, IS_MAC, LINUX_CAN, type LinuxCan } from "../../lib/platform";
import { ToolsPanel } from "../tools/panel";
import { TOOLS } from "../tools";
import { CloudPanel } from "../tools/cloud-tasks";
import { listedHere } from "../tools/types";
import { addDays, dayShort, monthYear } from "../../lib/format";

export type PanelProps = { go: (id: string) => void; pickColor: () => void; pickFont: () => void };

export type PanelDef = {
  id: string;
  title: string;
  /** For the small tiles in Apps and More, when the title is too long. */
  short?: string;
  icon: IconType;
  Comp: FC<PanelProps>;
  /** Guide words for the header: the span the panel is showing. Left out when
   *  the title already says it all. */
  guide?: (now: number) => string;
  /** Hidden on macOS and Linux, where it can't work. */
  windowsOnly?: boolean;
  /** Needs native code Linux doesn't have yet: left out there. */
  notOnLinux?: boolean;
  /** On Linux, what the desktop has to allow. */
  linuxNeeds?: keyof LinuxCan;
};

const short = (ms: number) => dayShort(ms);

const ALL_PANELS: PanelDef[] = [
  { id: "home", title: "Home", icon: House, Comp: HomePanel, guide: short },
  // Next to Home on purpose: News is opt-in, and this is where it's found.
  { id: "news", title: "News", icon: Newspaper, Comp: NewsPanel, guide: () => "Your own sources" },
  { id: "notifs", title: "App notifications", short: "Notifications", icon: BellRing, Comp: NotifsPanel, windowsOnly: true },
  { id: "agents", title: "Agents", icon: Bot, Comp: AgentsPanel, guide: () => "Live sessions" },
  { id: "cloud", title: "Cloud tasks", icon: Cloud, Comp: CloudPanel, guide: () => "Claude Code, T3 Code" },
  { id: "media", title: "Now playing", icon: Music, Comp: MediaPanel },
  { id: "volume", title: "Volume", icon: Volume2, Comp: VolumePanel },
  { id: "mail", title: "Mail", icon: Mail, Comp: MailPanel, guide: () => "Primary inbox" },
  { id: "calendar", title: "Calendar", icon: CalendarDays, Comp: CalendarPanel, guide: (n) => `${short(n)} – ${short(addDays(n, 6))}` },
  { id: "money", title: "Money", icon: IndianRupee, Comp: MoneyPanel, guide: (n) => monthYear(n) },
  { id: "ai", title: "AI usage", icon: Gauge, Comp: AiPanel, guide: () => "Claude · Codex · Antigravity" },
  { id: "clipboard", title: "Clipboard", icon: ClipboardList, Comp: ClipboardPanel, guide: () => "Last 200 copies" },
  { id: "downloads", title: "Downloads", icon: Download, Comp: DownloadsPanel },
  { id: "controls", title: "Quick controls", icon: SlidersHorizontal, Comp: ControlsPanel },
  { id: "shelf", title: "Shelf", icon: PackageOpen, Comp: ShelfPanel, guide: () => "Drop files here" },
  { id: "converter", title: "Image converter", icon: ImageUp, Comp: ConverterPanel },
  { id: "timers", title: "Timers", icon: Timer, Comp: TimersPanel },
  { id: "stats", title: "System", icon: Cpu, Comp: StatsPanel, guide: () => "Live" },
  { id: "running", title: "What's running", icon: Activity, Comp: RunningPanel, windowsOnly: true },
  { id: "tools", title: "Tools", icon: Wrench, Comp: ToolsPanel, guide: () => `${TOOLS.filter(listedHere).length} power tools` },
  { id: "screentime", title: "Screen time", icon: Hourglass, Comp: ScreenTimePanel },
  { id: "ticket", title: "Day ticket", icon: Ticket, Comp: TicketPanel, guide: short },
  { id: "weather", title: "Weather", icon: CloudSun, Comp: WeatherPanel },
  { id: "links", title: "Links", icon: Link, Comp: LinksPanel },
  { id: "emoji", title: "Emoji", icon: Smile, Comp: EmojiPanel, guide: () => "Click to copy" },
  { id: "color", title: "Colour picker", icon: Pipette, Comp: ColorPanel, linuxNeeds: "screen" },
  { id: "font", title: "Font finder", icon: Type, Comp: FontPanel, guide: () => "Point at any text", notOnLinux: true },
  { id: "message", title: "LED message", icon: MessageSquareText, Comp: MessagePanel },
  { id: "sounds", title: "Sounds", icon: Headphones, Comp: SoundsPanel, guide: () => "Synthesised" },
  { id: "scratch", title: "Scratchpad", icon: PenLine, Comp: ScratchpadPanel, guide: () => "Saved as you type" },
  { id: "notes", title: "Notes", icon: StickyNote, Comp: NotesPanel },
  { id: "snippets", title: "Snippets", icon: TextCursorInput, Comp: SnippetsPanel, guide: () => "Type a shortcut anywhere", notOnLinux: true },
];

const panelsHere = () => ALL_PANELS.filter((p) => !(p.windowsOnly && (IS_MAC || IS_LINUX)) && !(IS_LINUX && (p.notOnLinux || (p.linuxNeeds && !LINUX_CAN[p.linuxNeeds]))));

export const PANELS: PanelDef[] = panelsHere();
// A window manager that starts after Aru can allow more (system/x11.rs).
if (IS_LINUX && typeof window !== "undefined") window.addEventListener("aru:can", () => PANELS.splice(0, PANELS.length, ...panelsHere()));

export const panelById = (id: string | undefined) => PANELS.find((p) => p.id === id);
