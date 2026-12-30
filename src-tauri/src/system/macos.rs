//! Small macOS helpers shared by the notch and the system panels: running
//! AppleScript, the frontmost app, idle time, the mouse button, and where
//! the MacBook's camera notch is.
//!
//! Background loops call these off the main thread, so each Objective-C call
//! runs inside its own autorelease pool and only uses thread-safe AppKit
//! classes (NSWorkspace, NSPasteboard). NSScreen is main-thread only: the
//! screens are measured there (`screens`).

use std::process::Command;
use std::sync::OnceLock;

use objc2::rc::autoreleasepool;
use objc2::runtime::AnyObject;
use objc2::MainThreadMarker;
use objc2_app_kit::{NSApplicationActivationOptions, NSRunningApplication, NSScreen, NSWorkspace};

/// Run an AppleScript and return what it printed.
pub fn osascript(script: &str) -> Result<String, String> {
    let out = Command::new("/usr/bin/osascript").arg("-e").arg(script).output().map_err(|e| e.to_string())?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
    }
}

/// Whether an app with this bundle id is running. Asking this way never
/// launches the app or triggers an Automation prompt.
pub fn running(bundle_id: &str) -> bool {
    autoreleasepool(|_| {
        let apps = NSWorkspace::sharedWorkspace().runningApplications();
        apps.iter().any(|a| a.bundleIdentifier().is_some_and(|b| b.to_string() == bundle_id))
    })
}

/// Processes of apps that show in the Dock: Activity Monitor's "Apps".
pub fn regular_app_pids() -> std::collections::HashSet<u32> {
    use objc2_app_kit::NSApplicationActivationPolicy;
    autoreleasepool(|_| {
        NSWorkspace::sharedWorkspace()
            .runningApplications()
            .iter()
            .filter(|a| a.activationPolicy() == NSApplicationActivationPolicy::Regular)
            .map(|a| a.processIdentifier() as u32)
            .collect()
    })
}

/// Name of the app in front, e.g. "Safari".
pub fn frontmost() -> Option<String> {
    autoreleasepool(|_| {
        let app = NSWorkspace::sharedWorkspace().frontmostApplication()?;
        app.localizedName().map(|n| n.to_string())
    })
}

/// The language people see their Mac in, such as "de-DE".
pub fn language() -> Option<String> {
    autoreleasepool(|_| objc2_foundation::NSLocale::preferredLanguages().iter().next().map(|l| l.to_string()))
}

/// The ways Apple writes a language, best first: "pt-BR" is "pt_BR" in the
/// system's own apps, and Chinese goes by country or by script.
fn spellings(lang: &str) -> Vec<String> {
    let parts: Vec<&str> = lang.split('-').collect();
    let base = parts[0];
    let script = parts.get(1).copied().filter(|p| p.len() == 4);
    let place = parts.iter().skip(1).copied().find(|p| p.len() != 4);
    let mut all = vec![lang.replace('-', "_"), lang.to_string()];
    // "sr-Latn-RS" is written in Latin letters before it's any Serbian.
    all.extend(script.iter().filter(|_| base != "zh").flat_map(|s| [format!("{base}_{s}"), format!("{base}-{s}")]));
    match base {
        "zh" => {
            // Hong Kong, Macao and Taiwan write the traditional characters.
            let traditional = script.map_or(matches!(place, Some("HK" | "MO" | "TW")), |s| s == "Hant");
            if traditional {
                all.extend(place.map(|c| format!("zh_{c}")));
                all.extend((place == Some("MO")).then(|| "zh_HK".into()));
                all.extend(["zh_TW".into(), "zh-Hant".into()]);
            } else {
                all.extend(["zh_CN".into(), "zh-Hans".into()]);
            }
        }
        "nb" => all.push("no".into()),
        _ => {}
    }
    all.push(base.to_string());
    let mut seen = std::collections::HashSet::new();
    all.retain(|l| seen.insert(l.clone()));
    all
}

/// An app's name in a language, as Finder shows it. None: it has none.
pub fn name_in(app: &std::path::Path, lang: &str) -> Option<String> {
    use objc2_foundation::NSString;
    let resources = app.join("Contents/Resources");
    let spellings = spellings(lang);
    autoreleasepool(|_| {
        // SAFETY: Foundation's own reader of property lists, asked only for
        // values that are checked to be there and to be what is expected.
        let read = |p: &std::path::Path| -> *mut AnyObject {
            let path = NSString::from_str(&p.to_string_lossy());
            unsafe { objc2::msg_send![objc2::class!(NSDictionary), dictionaryWithContentsOfFile: &*path] }
        };
        let get = |from: *mut AnyObject, key: &str| -> *mut AnyObject {
            let is_dict = !from.is_null() && unsafe { objc2::msg_send![from, isKindOfClass: objc2::class!(NSDictionary)] };
            if !is_dict {
                return std::ptr::null_mut();
            }
            let key = NSString::from_str(key);
            unsafe { objc2::msg_send![from, objectForKey: &*key] }
        };
        let name = |of: *mut AnyObject| {
            ["CFBundleDisplayName", "CFBundleName"].iter().find_map(|k| {
                let v = unsafe { get(of, k).as_ref() }?.downcast_ref::<NSString>()?.to_string();
                // Some names say where they may be broken at the end of a line.
                Some(v.replace('\u{ad}', "")).filter(|n| !n.trim().is_empty())
            })
        };
        // The system's apps keep every language in one file, others a folder for each.
        let table = resources.join("InfoPlist.loctable");
        if table.exists() {
            let all = read(&table);
            return spellings.iter().find_map(|l| name(get(all, l)));
        }
        spellings.iter().map(|l| resources.join(format!("{l}.lproj/InfoPlist.strings"))).find(|p| p.exists()).and_then(|p| name(read(&p)))
    })
}

/// AppKit keeps windows below the menu bar ("constrains" their frame). The
/// notch lives in the menu bar, so the window class Tauri made it with gets
/// its own `constrainFrameRect:toScreen:` that leaves the frame alone for
/// windows at status level (25) or above and asks NSWindow for the rest.
///
/// This adds the method to the class itself rather than swapping the window
/// to a subclass: tao finds "super" with `[self superclass]`, so a subclass
/// makes its `sendEvent:` call itself forever. Main thread only.
pub fn unconstrain(window: &objc2_app_kit::NSWindow) {
    use objc2::ffi;
    use objc2::runtime::{AnyClass, AnyObject, Imp, Sel};
    use objc2_foundation::NSRect;
    use std::sync::OnceLock;

    type Constrain = unsafe extern "C-unwind" fn(*mut AnyObject, Sel, NSRect, *mut AnyObject) -> NSRect;
    // NSWindow's own implementation, for every other window.
    static ORIGINAL: OnceLock<usize> = OnceLock::new();
    static ADDED: std::sync::Mutex<Vec<usize>> = std::sync::Mutex::new(Vec::new());

    unsafe extern "C-unwind" fn keep(this: *mut AnyObject, cmd: Sel, rect: NSRect, screen: *mut AnyObject) -> NSRect {
        // SAFETY: `this` is a live NSWindow; AppKit is calling one of its methods.
        let level: isize = unsafe { objc2::msg_send![&*this, level] };
        if level >= 25 {
            return rect;
        }
        match ORIGINAL.get() {
            // SAFETY: the stored pointer is NSWindow's own constrainFrameRect:toScreen:.
            Some(&imp) => unsafe { std::mem::transmute::<usize, Constrain>(imp)(this, cmd, rect, screen) },
            None => rect,
        }
    }

    let sel = objc2::sel!(constrainFrameRect:toScreen:);
    let obj: &AnyObject = window.as_ref();
    let cls: &AnyClass = obj.class();
    let key = cls as *const AnyClass as usize;
    let Ok(mut added) = ADDED.lock() else { return };
    if added.contains(&key) {
        return;
    }
    // SAFETY: plain runtime lookups; NSWindow defines this method.
    unsafe {
        let base = ffi::class_getInstanceMethod(objc2::class!(NSWindow), sel);
        if base.is_null() {
            return;
        }
        let Some(orig) = ffi::method_getImplementation(base) else { return };
        let _ = ORIGINAL.set(orig as usize);
        let types = ffi::method_getTypeEncoding(base);
        let imp: Imp = std::mem::transmute::<Constrain, Imp>(keep as Constrain);
        // Adds the override only if this class doesn't define one itself.
        if ffi::class_addMethod(key as *mut AnyClass, sel, imp, types).as_bool() {
            crate::life::log(&format!("notch: {} keeps windows at status level where they are", cls.name().to_string_lossy()));
        }
    }
    added.push(key);
}

/// Process id of the app in front (0 if none).
pub fn frontmost_pid() -> i32 {
    autoreleasepool(|_| NSWorkspace::sharedWorkspace().frontmostApplication().map(|a| a.processIdentifier()).unwrap_or(0))
}

/// The bundle id of the app with windows that this process is, if it is one
/// (not a command-line program or a background helper).
pub fn app_bundle(pid: i32) -> Option<String> {
    use objc2_app_kit::NSApplicationActivationPolicy;
    autoreleasepool(|_| {
        let app = NSRunningApplication::runningApplicationWithProcessIdentifier(pid)?;
        if app.activationPolicy() != NSApplicationActivationPolicy::Regular {
            return None;
        }
        Some(app.bundleIdentifier().map(|b| b.to_string()).unwrap_or_default())
    })
}

/// Bring the app with this process id back to the front.
pub fn activate_pid(pid: i32) {
    if pid <= 0 || pid as u32 == std::process::id() {
        return;
    }
    autoreleasepool(|_| {
        if let Some(app) = NSRunningApplication::runningApplicationWithProcessIdentifier(pid) {
            #[allow(deprecated)]
            app.activateWithOptions(NSApplicationActivationOptions::ActivateIgnoringOtherApps);
        }
    });
}

/// Finder's icon for a file or app, as PNG bytes `px` wide. Only that size is
/// drawn: an icon holds every size up to 1024 px, and unpacking them all took
/// tens of MB an app, which macOS 26 left with Aru (500 MB after one search).
pub fn icon_png(path: &str, px: u32) -> Option<Vec<u8>> {
    use objc2::AnyThread;
    use objc2_app_kit::{NSBitmapImageFileType, NSBitmapImageRep};
    use objc2_foundation::{NSDictionary, NSPoint, NSRect, NSSize};
    let png = autoreleasepool(|_| {
        let img = NSWorkspace::sharedWorkspace().iconForFile(&objc2_foundation::NSString::from_str(path));
        let mut size = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(px.into(), px.into()));
        // SAFETY: `size` outlives the call, and no hints are given.
        let drawn = unsafe { img.CGImageForProposedRect_context_hints(&mut size, None, None) }?;
        let bmp = NSBitmapImageRep::initWithCGImage(NSBitmapImageRep::alloc(), &drawn);
        let data = unsafe { bmp.representationUsingType_properties(NSBitmapImageFileType::PNG, &NSDictionary::new()) }?;
        Some(data.to_vec())
    })?;
    let img = image::load_from_memory_with_format(&png, image::ImageFormat::Png).ok()?;
    let img = if img.width() != px { img.resize(px, px, image::imageops::FilterType::Lanczos3) } else { img };
    let mut out = std::io::Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Png).ok()?;
    Some(out.into_inner())
}

#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGEventSourceSecondsSinceLastEventType(state: i32, event_type: u32) -> f64;
    fn CGEventSourceButtonState(state: i32, button: u32) -> bool;
}

/// kCGEventSourceStateHIDSystemState: the hardware, not just this app.
const HID_STATE: i32 = 1;

/// Seconds since the last keyboard or mouse input.
pub fn idle_secs() -> u64 {
    // kCGAnyInputEventType is ~0.
    let s = unsafe { CGEventSourceSecondsSinceLastEventType(HID_STATE, u32::MAX) };
    if s.is_finite() && s > 0.0 {
        s as u64
    } else {
        0
    }
}

/// Whether the primary mouse button (or trackpad click) is held.
pub fn left_button_down() -> bool {
    unsafe { CGEventSourceButtonState(HID_STATE, 0) }
}

/// The pointer, in points from the main screen's top-left corner.
pub fn cursor() -> (i32, i32) {
    crate::tools::mouse_helpers::kit::input::cursor()
}

/// The camera notch in a screen's top edge, as fractions of its width:
/// (left edge, right edge).
fn camera(screen: &NSScreen) -> Option<(f64, f64)> {
    let frame = screen.frame();
    if screen.safeAreaInsets().top <= 0.0 || frame.size.width <= 0.0 {
        return None;
    }
    let left = screen.auxiliaryTopLeftArea();
    let right = screen.auxiliaryTopRightArea();
    let l = (left.origin.x + left.size.width - frame.origin.x) / frame.size.width;
    let r = (right.origin.x - frame.origin.x) / frame.size.width;
    (r > l && l > 0.0 && r < 1.0).then_some((l, r))
}

/// Every screen, in points from the main screen's top-left corner. Call from
/// the main thread (empty anywhere else).
pub fn screens() -> Vec<crate::screens::Screen> {
    use objc2::msg_send;
    use objc2::runtime::AnyObject;
    use objc2_foundation::NSString;
    #[link(name = "CoreGraphics", kind = "framework")]
    extern "C" {
        fn CGDisplayVendorNumber(display: u32) -> u32;
        fn CGDisplayModelNumber(display: u32) -> u32;
        fn CGDisplaySerialNumber(display: u32) -> u32;
    }
    let Some(mtm) = MainThreadMarker::new() else { return Vec::new() };
    autoreleasepool(|_| {
        let all = NSScreen::screens(mtm);
        // The first screen is the one with the menu bar. AppKit measures up
        // from its bottom edge, windows are placed down from its top.
        let Some(top) = all.iter().next().map(|s| s.frame().size.height) else { return Vec::new() };
        all.iter()
            .enumerate()
            .map(|(i, s)| {
                let f = s.frame();
                // SAFETY: AppKit's documented way to the display number, then
                // plain queries by that number. Messages to nil answer 0.
                let id = unsafe {
                    let about: *mut AnyObject = msg_send![&*s, deviceDescription];
                    let number: *mut AnyObject = msg_send![about, objectForKey: &*NSString::from_str("NSScreenNumber")];
                    let d: u32 = msg_send![number, unsignedIntValue];
                    format!("{}-{}-{}", CGDisplayVendorNumber(d), CGDisplayModelNumber(d), CGDisplaySerialNumber(d))
                };
                crate::screens::Screen {
                    id,
                    name: s.localizedName().to_string(),
                    main: i == 0,
                    area: (f.origin.x.round() as i32, (top - f.origin.y - f.size.height).round() as i32, f.size.width.round() as i32, f.size.height.round() as i32),
                    scale: s.backingScaleFactor(),
                    camera: camera(&s),
                    safe_top: s.safeAreaInsets().top.round() as i32,
                }
            })
            .collect()
    })
}

/// Take a window out of full screen and wait until it has landed (the
/// animation takes about a second). Hidden on the way, it comes back by itself
/// when the animation ends. Not on the main thread.
pub fn leave_full_screen(w: &tauri::WebviewWindow) {
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::sync::Once;

    static LANDED: AtomicU32 = AtomicU32::new(0);
    static LISTEN: Once = Once::new();
    LISTEN.call_once(|| {
        let name = objc2_foundation::NSString::from_str("NSWindowDidExitFullScreenNotification");
        let block = block2::RcBlock::new(|_note: *mut AnyObject| {
            LANDED.fetch_add(1, Ordering::SeqCst);
        });
        let nil: *mut AnyObject = std::ptr::null_mut();
        // SAFETY: plain calls on the default centre, which may be used from
        // any thread and keeps the observer for the life of the app.
        autoreleasepool(|_| unsafe {
            let center: *mut AnyObject = objc2::msg_send![objc2::class!(NSNotificationCenter), defaultCenter];
            let _: *mut AnyObject = objc2::msg_send![center, addObserverForName: &*name, object: nil, queue: nil, usingBlock: &*block];
        });
    });
    let before = LANDED.load(Ordering::SeqCst);
    let _ = w.set_fullscreen(false);
    for _ in 0..40 {
        std::thread::sleep(std::time::Duration::from_millis(100));
        if LANDED.load(Ordering::SeqCst) != before {
            return;
        }
    }
}

/// Keep Aru (and its notch) running when someone "quits" it on a Mac.
///
/// Cmd+Q, Quit in the app menu and Quit in the Dock all ask AppKit to
/// terminate. Aru answers that the way it answers closing the window: the
/// window hides, the Dock icon goes, and the notch stays. Only the tray's
/// "Quit Aru" (which ends the event loop directly, not through AppKit) really
/// quits. Logging out, restarting and shutting down still quit at once: macOS
/// posts NSWorkspaceWillPowerOffNotification first, and Aru lets the
/// terminate through after that.
///
/// `applicationShouldTerminate:` is added to tao's own app-delegate class
/// (tao doesn't define it), the same way as `unconstrain`. Main thread only.
pub fn keep_running_on_quit(app: &tauri::AppHandle) {
    use objc2::ffi;
    use objc2::runtime::{AnyClass, AnyObject, Imp, Sel};
    use std::sync::Mutex;
    use std::time::{Duration, Instant};

    static APP: OnceLock<tauri::AppHandle> = OnceLock::new();
    // When macOS last said so. Someone can still cancel a log out, and Cmd+Q
    // goes back to hiding the window then.
    static POWERING_OFF: Mutex<Option<Instant>> = Mutex::new(None);
    const LOG_OUT_TAKES: Duration = Duration::from_secs(120);
    const TERMINATE_CANCEL: usize = 0;
    const TERMINATE_NOW: usize = 1;

    type ShouldTerminate = unsafe extern "C-unwind" fn(*mut AnyObject, Sel, *mut AnyObject) -> usize;
    unsafe extern "C-unwind" fn should_terminate(_this: *mut AnyObject, _cmd: Sel, _sender: *mut AnyObject) -> usize {
        if POWERING_OFF.lock().is_ok_and(|at| at.is_some_and(|t| t.elapsed() < LOG_OUT_TAKES)) {
            crate::life::log("macOS is logging out or shutting down; quitting");
            return TERMINATE_NOW;
        }
        crate::life::log("Quit from the menu or Dock: hiding the window, keeping the notch");
        if let Some(app) = APP.get() {
            crate::hide_main(app);
        }
        TERMINATE_CANCEL
    }

    if APP.set(app.clone()).is_err() {
        return;
    }
    let Some(mtm) = MainThreadMarker::new() else { return };
    let nsapp = objc2_app_kit::NSApplication::sharedApplication(mtm);
    // SAFETY: plain runtime calls on the live shared application and its delegate.
    unsafe {
        let delegate: *mut AnyObject = objc2::msg_send![&*nsapp, delegate];
        if delegate.is_null() {
            crate::life::log("quit guard: no app delegate; Cmd+Q will quit");
            return;
        }
        let cls: &AnyClass = (*delegate).class();
        let imp: Imp = std::mem::transmute::<ShouldTerminate, Imp>(should_terminate as ShouldTerminate);
        let added = ffi::class_addMethod(cls as *const AnyClass as *mut AnyClass, objc2::sel!(applicationShouldTerminate:), imp, c"Q@:@".as_ptr()).as_bool();
        crate::life::log(&format!("quit guard on {}: {}", cls.name().to_string_lossy(), if added { "on" } else { "class already had one" }));

        let center: *mut AnyObject = objc2::msg_send![&*NSWorkspace::sharedWorkspace(), notificationCenter];
        let name = objc2_foundation::NSString::from_str("NSWorkspaceWillPowerOffNotification");
        let block = block2::RcBlock::new(|_note: *mut AnyObject| {
            if let Ok(mut at) = POWERING_OFF.lock() {
                *at = Some(Instant::now());
            }
        });
        let nil: *mut AnyObject = std::ptr::null_mut();
        let observer: *mut AnyObject = objc2::msg_send![center, addObserverForName: &*name, object: nil, queue: nil, usingBlock: &*block];
        let _ = observer; // kept by the centre for the life of the app
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn languages_as_apple_writes_them() {
        let after = |l: &str| spellings(l).split_off(2).join(" ");
        assert_eq!(after("zh-HK"), "zh_TW zh-Hant zh");
        assert_eq!(after("zh-Hant-MO"), "zh_MO zh_HK zh_TW zh-Hant zh");
        assert_eq!(after("zh-Hans-HK"), "zh_CN zh-Hans zh");
        assert_eq!(after("zh-CN"), "zh-Hans zh");
        assert_eq!(after("sr-Latn-RS"), "sr_Latn sr-Latn sr");
        assert_eq!(after("pt-BR"), "pt");
        assert_eq!(after("nb-NO"), "no nb");
    }

    #[test]
    fn apps_have_icons_and_names_in_other_languages() {
        let calendar = Path::new("/System/Applications/Calendar.app");
        assert_eq!(name_in(calendar, "de-DE").as_deref(), Some("Kalender"));
        assert_eq!(name_in(Path::new("/System/Applications/System Settings.app"), "de").as_deref(), Some("Systemeinstellungen"));
        assert!(name_in(calendar, "zh-Hans-CN").is_some_and(|n| !n.is_ascii()));
        assert_eq!(name_in(calendar, "xx"), None);
        let icon = icon_png("/System/Applications/Calendar.app", 64).and_then(|p| image::load_from_memory(&p).ok()).expect("an icon").to_rgba8();
        assert_eq!(icon.dimensions(), (64, 64));
        assert!(icon.get_pixel(32, 32)[3] > 200 && icon.get_pixel(0, 0)[3] < 50, "the icon isn't drawn");
        assert_eq!(name_in(Path::new("/nope.app"), "de"), None);
    }
}
