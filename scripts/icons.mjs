// Writes src/ui/icons.ts and src/ui/iconsets/*.ts: every icon Aru uses, in each
// style Settings offers. To use a new icon, add it to NAMES (its Lucide name,
// then its Phosphor name) and run:
//
//   node scripts/icons.mjs
//
// The styles are kept as shapes in this repo, so the app carries only the
// icons it draws, and each style loads only when someone picks it.
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";

const NAMES = Object.fromEntries(
  `
  Activity pulse                   AlertTriangle warning            AppWindow app-window             Archive archive
  ArrowDown arrow-down             ArrowDownLeft arrow-down-left    ArrowLeft arrow-left
  ArrowRight arrow-right           ArrowRightLeft arrows-left-right ArrowUp arrow-up
  ArrowUpRight arrow-up-right      Bell bell                        BellOff bell-slash
  BellRing bell-ringing            Bluetooth bluetooth              BookKey password
  Bot robot                        Building2 buildings              Calculator calculator
  CalendarDays calendar-dots       CalendarPlus calendar-plus       Camera camera
  Check check                      ChevronDown caret-down           ChevronLeft caret-left
  ChevronRight caret-right         ChevronUp caret-up               ClipboardList clipboard-text
  ClipboardPaste clipboard         ClipboardType clipboard-text     Clock clock
  Cloud cloud                      CloudDrizzle cloud-rain          CloudFog cloud-fog
  CloudLightning cloud-lightning   CloudRain cloud-rain             CloudSun cloud-sun
  Code2 code                       Coffee coffee                    Command command
  Copy copy                        CornerDownLeft arrow-elbow-down-left Cpu cpu
  Crop crop                        Crosshair crosshair              Download download-simple
  Droplet drop                     Eraser eraser                    Expand arrows-out
  ExternalLink arrow-square-out    Eye eye                          EyeOff eye-slash
  File file                        FileCode file-code               FileLock file-lock
  FilePlus file-plus               FileSearch file-magnifying-glass FileSpreadsheet file-xls
  FileText file-text               Film film-strip                  Flame flame
  Folder folder                    FolderMinus folder-minus         FolderOpen folder-open
  FolderPlus folder-plus           Gauge gauge                      Globe globe
  Globe2 globe-hemisphere-west     Hand hand                        Headphones headphones
  History clock-counter-clockwise  Hourglass hourglass-medium       House house
  Image image                      ImageUp image-square             Import download
  Inbox tray                       IndianRupee currency-inr         KeyRound key
  Keyboard keyboard                Languages translate              Layers stack
  LayoutDashboard layout           LayoutGrid squares-four          Link link
  Link2 link-simple-horizontal     Loader2 circle-notch             Locate gps
  LocateFixed gps-fix              Lock lock-simple                 Mail envelope-simple
  MailOpen envelope-simple-open    MapPin map-pin                   MessageSquareText chat-text
  Mic microphone                   MicOff microphone-slash          Minus minus
  Monitor monitor                  MonitorSmartphone devices        Moon moon
  MousePointer2 cursor             MousePointerClick cursor-click   Move arrows-out-cardinal
  MoveDiagonal arrows-out-simple   MoveUpRight arrow-up-right       Music music-notes
  Navigation navigation-arrow      Newspaper newspaper              NotebookPen notebook
  PackageOpen package              PanelLeft sidebar-simple         Paperclip paperclip
  Pause pause                      PenLine pencil-simple-line       Pencil pencil-simple
  Pin push-pin                     PinOff push-pin-slash            Pipette eyedropper
  Play play                        Plus plus                        Presentation presentation
  RefreshCw arrows-clockwise       Repeat repeat                    Replace swap
  Rocket rocket-launch             RotateCcw arrow-counter-clockwise Ruler ruler
  Save floppy-disk                 Scaling resize                   ScanText scan
  Search magnifying-glass          Server hard-drives               Settings gear-six
  Share2 share-network             ShieldBan shield-slash           ShieldCheck shield-check         SkipBack skip-back
  SkipForward skip-forward         SlidersHorizontal sliders-horizontal Smile smiley
  Snowflake snowflake              Sparkles sparkle                 Square square
  SquareTerminal terminal-window   Star star                        StickyNote note
  Sun sun                          SunMoon circle-half              Sunrise sun-horizon
  Sunset sun-horizon               TextCursorInput textbox          Ticket ticket
  Timer timer
  Trash2 trash                     Trees tree-evergreen             Type text-t
  Undo2 arrow-u-up-left            Variable function                VenetianMask mask-happy
  Video video-camera               Volume1 speaker-low              Volume2 speaker-high
  VolumeX speaker-x                Wand2 magic-wand                 Waves waves
  Wind wind                        WrapText text-align-left         Wrench wrench
  X x                              XCircle x-circle                 Zap lightning
  ZoomIn magnifying-glass-plus
  `
    .trim()
    .split(/\s+/)
    .reduce((rows, w, i, all) => (i % 2 ? rows : [...rows, [w, all[i + 1]]]), []),
);

/** Shapes that are only a line. Filled in, Phosphor turns them into a box with
 *  the line cut out, so the solid style keeps a thick line. */
const LINES = /^(x|magnifying-glass.*|download.*|translate|scan|check|minus|plus|square|text-t|text-align-left|code|command|crop|function|bluetooth|currency-inr|wind|waves|snowflake|circle-notch|resize|swap|textbox|scan|pulse|link.*|paperclip|caret-.*|arrow-.*|arrows-.*|repeat|sliders-horizontal)$/;
/** Icons that are also drawn filled in: a starred message, Play, a pinned window. */
const SOLID = ["Star", "Play", "Pause", "Pin"];

const shapes = (weight, name) => {
  const svg = readFileSync(new URL(`../node_modules/@phosphor-icons/core/assets/${weight}/${name}${weight === "regular" ? "" : `-${weight}`}.svg`, import.meta.url), "utf8");
  const paths = [...svg.matchAll(/<path d="([^"]+)"\/>/g)].map((m) => m[1]);
  if (!paths.length || paths.length !== svg.split("<").length - 3) throw new Error(`${name} (${weight}) holds something other than paths`);
  return paths;
};

const HEAD = "// Written by scripts/icons.mjs. Change that, not this.\n";
const out = new URL("../src/ui/iconsets/", import.meta.url);
mkdirSync(out, { recursive: true });
for (const [style, weight, line] of [["thin", "regular", "regular"], ["bold", "bold", "bold"], ["solid", "fill", "bold"]]) {
  const set = {};
  for (const [icon, name] of Object.entries(NAMES)) set[icon] = shapes(LINES.test(name) ? line : weight, name);
  for (const icon of SOLID) set[`${icon}+`] = shapes("fill", NAMES[icon]);
  const rows = Object.entries(set).map(([k, v]) => `  ${/\W/.test(k) ? JSON.stringify(k) : k}: ${JSON.stringify(v)},`);
  writeFileSync(new URL(`${style}.ts`, out), `${HEAD}// Phosphor Icons (MIT), phosphoricons.com\nconst shapes: Record<string, string[]> = {\n${rows.join("\n")}\n};\nexport default shapes;\n`);
}

const icons = Object.keys(NAMES);
writeFileSync(
  new URL("../icons.ts", out),
  `${HEAD}import {\n${icons.map((n) => `  ${n} as L${n},`).join("\n")}\n} from "lucide-react";
import { styled } from "./styled-icon";

export type { IconType } from "./styled-icon";
${icons.map((n) => `export const ${n} = /* @__PURE__ */ styled(${JSON.stringify(n)}, L${n});`).join("\n")}
`,
);
console.log(`${icons.length} icons written`);
