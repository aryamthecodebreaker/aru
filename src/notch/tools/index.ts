// Every tool in the Tools panel, in the order they show. One file per tool
// (./<id>.tsx) plus, if it needs native code, src-tauri/src/tools/<id>.rs.
// See ./README.md.
import { openTool, type ToolDef } from "./types";
import { tool as textGrab } from "./text-grab";
import { tool as pasteAs } from "./paste-as";
import { tool as autoDark } from "./auto-dark";
import { tool as pinOnTop } from "./pin-on-top";
import { tool as keepAwake } from "./keep-awake";
import { tool as colourPicker } from "./colour-picker";
import { tool as commandBar } from "./command-bar";
import { tool as appLauncher } from "./app-launcher";
import { tool as imageResizer } from "./image-resizer";
import { tool as screenRuler } from "./screen-ruler";
import { tool as mouseHelpers } from "./mouse-helpers";
import { tool as windowCrop } from "./window-crop";
import { tool as zoomDraw } from "./zoom-draw";
import { tool as dragWindows } from "./drag-windows";
import { tool as accentPicker } from "./accent-picker";
import { tool as bulkRename } from "./bulk-rename";
import { tool as fileInUse } from "./file-in-use";
import { tool as quickLook } from "./quick-look";
import { tool as fileTemplates } from "./file-templates";
import { tool as filePreviews } from "./file-previews";
import { tool as registryViewer } from "./registry-viewer";
import { tool as hostsFile } from "./hosts-file";
import { tool as envVars } from "./env-vars";
import { tool as windowLayouts } from "./window-layouts";
import { tool as appSets } from "./app-sets";
import { tool as keyRemapper } from "./key-remapper";
import { tool as shortcutSheet } from "./shortcut-sheet";
import { tool as shareMouse } from "./share-mouse";
import { tool as commandHelper } from "./command-helper";
import { tool as monitorControls } from "./monitor-controls";
import { tool as windowHopper } from "./window-hopper";
import { tool as chromeTabs } from "./chrome-tabs";
import { tool as cloudTasks } from "./cloud-tasks";
import { tool as worldClock } from "./world-clock";
import { tool as translate } from "./translate";

export const TOOLS: ToolDef[] = [
  worldClock,
  translate,
  textGrab,
  pasteAs,
  autoDark,
  pinOnTop,
  chromeTabs,
  keepAwake,
  colourPicker,
  commandBar,
  appLauncher,
  imageResizer,
  screenRuler,
  mouseHelpers,
  windowCrop,
  zoomDraw,
  dragWindows,
  accentPicker,
  bulkRename,
  fileInUse,
  quickLook,
  fileTemplates,
  filePreviews,
  registryViewer,
  cloudTasks,
  hostsFile,
  envVars,
  windowLayouts,
  appSets,
  keyRemapper,
  shortcutSheet,
  shareMouse,
  commandHelper,
  monitorControls,
  windowHopper,
];

export const toolById = (id: string | undefined) => TOOLS.find((t) => t.id === id);

/** Whether files dropped on the notch now belong to the open tool. */
export const toolTakesFiles = () => !!toolById(openTool.get() ?? undefined)?.takesFiles;
