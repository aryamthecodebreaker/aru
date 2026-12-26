/** Which desktop Aru is running on, for wording and the few panels that
 *  only work on some of them. The webview's user agent says Macintosh on
 *  macOS and Linux (X11 or Wayland) on Linux. */
const UA = typeof navigator !== "undefined" ? `${navigator.platform || ""} ${navigator.userAgent || ""}` : "";

export const IS_MAC = /Mac/i.test(UA);

export const IS_LINUX = !IS_MAC && /Linux|X11/i.test(UA) && !/Android/i.test(UA);

export type Os = "windows" | "mac" | "linux";

export const OS: Os = IS_MAC ? "mac" : IS_LINUX ? "linux" : "windows";

/** What this Linux desktop lets Aru do (src-tauri/src/system/x11.rs says so
 *  before the page starts). Everything, in the demo. */
export type LinuxCan = { screen: boolean; windows: boolean; above: boolean; place: boolean };
export const LINUX_CAN: LinuxCan = (typeof window !== "undefined" && (window as { __ARU_LINUX__?: LinuxCan }).__ARU_LINUX__) || { screen: true, windows: true, above: true, place: true };

/** "this Mac" / "this PC", for sentences like "Everything stays on this PC". */
export const THIS_COMPUTER = IS_MAC ? "this Mac" : IS_LINUX ? "this computer" : "this PC";

/** Where passwords and calendar links are kept. */
export const SECRET_STORE = IS_MAC ? "the macOS Keychain" : IS_LINUX ? "your keyring (GNOME Keyring or KWallet)" : "Windows Credential Manager";

/** The file manager, for "Show in Finder" buttons. */
export const FILE_MANAGER = IS_MAC ? "Finder" : IS_LINUX ? "Files" : "Explorer";

/** The operating system's name, for "macOS stays as you set it". */
export const OS_NAME = IS_MAC ? "macOS" : IS_LINUX ? "Linux" : "Windows";
