/** Which desktop Aru is running on, for wording and the few panels that
 *  only work on one of them. The webview's user agent says Macintosh on macOS. */
export const IS_MAC = typeof navigator !== "undefined" && /Mac/i.test(navigator.platform || navigator.userAgent);

/** "this Mac" / "this PC", for sentences like "Everything stays on this PC". */
export const THIS_COMPUTER = IS_MAC ? "this Mac" : "this PC";

/** Where passwords and calendar links are kept. */
export const SECRET_STORE = IS_MAC ? "the macOS Keychain" : "Windows Credential Manager";

/** The file manager, for "Show in Finder" buttons. */
export const FILE_MANAGER = IS_MAC ? "Finder" : "Explorer";
