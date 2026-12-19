//! Small macOS helpers shared by the notch and the system panels: running
//! AppleScript, the frontmost app, idle time, the mouse button, and where
//! the MacBook's camera notch is.
//!
//! Background loops call these off the main thread, so each Objective-C call
//! runs inside its own autorelease pool and only uses thread-safe AppKit
//! classes (NSWorkspace, NSPasteboard). NSScreen is main-thread only: the
//! notch is measured once at start-up from `setup`.

use std::process::Command;
use std::sync::OnceLock;

use objc2::rc::autoreleasepool;
use objc2::MainThreadMarker;
use objc2_app_kit::{NSApplicationActivationOptions, NSRunningApplication, NSScreen, NSWorkspace};

/// Run an AppleScript and return what it printed.
pub fn osascript(script: &str) -> Result<String, String> {
    let out = Command::new("/usr/bin/osascript")
        .arg("-e")
        .arg(script)
        .output()
        .map_err(|e| e.to_string())?;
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
        apps.iter().any(|a| {
            a.bundleIdentifier()
                .is_some_and(|b| b.to_string() == bundle_id)
        })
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

    type Constrain =
        unsafe extern "C-unwind" fn(*mut AnyObject, Sel, NSRect, *mut AnyObject) -> NSRect;
    // NSWindow's own implementation, for every other window.
    static ORIGINAL: OnceLock<usize> = OnceLock::new();
    static ADDED: std::sync::Mutex<Vec<usize>> = std::sync::Mutex::new(Vec::new());

    unsafe extern "C-unwind" fn keep(
        this: *mut AnyObject,
        cmd: Sel,
        rect: NSRect,
        screen: *mut AnyObject,
    ) -> NSRect {
        // SAFETY: `this` is a live NSWindow; AppKit is calling one of its methods.
        let level: isize = unsafe { objc2::msg_send![&*this, level] };
        if level >= 25 {
            return rect;
        }
        match ORIGINAL.get() {
            // SAFETY: the stored pointer is NSWindow's own constrainFrameRect:toScreen:.
            Some(&imp) => unsafe {
                std::mem::transmute::<usize, Constrain>(imp)(this, cmd, rect, screen)
            },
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
        let Some(orig) = ffi::method_getImplementation(base) else {
            return;
        };
        let _ = ORIGINAL.set(orig as usize);
        let types = ffi::method_getTypeEncoding(base);
        let imp: Imp = std::mem::transmute::<Constrain, Imp>(keep as Constrain);
        // Adds the override only if this class doesn't define one itself.
        if ffi::class_addMethod(key as *mut AnyClass, sel, imp, types).as_bool() {
            crate::life::log(&format!(
                "notch: {} keeps windows at status level where they are",
                cls.name().to_string_lossy()
            ));
        }
    }
    added.push(key);
}

/// Process id of the app in front (0 if none).
pub fn frontmost_pid() -> i32 {
    autoreleasepool(|_| {
        NSWorkspace::sharedWorkspace()
            .frontmostApplication()
            .map(|a| a.processIdentifier())
            .unwrap_or(0)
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

/// Finder's icon for a file or app, as PNG bytes `px` wide. The icon holds
/// several sizes; the smallest one at least `px` wide is used.
pub fn icon_png(path: &str, px: u32) -> Option<Vec<u8>> {
    use objc2::runtime::AnyObject;
    use objc2_app_kit::{NSBitmapImageFileType, NSBitmapImageRep};
    use objc2_foundation::NSDictionary;
    let png = autoreleasepool(|_| {
        let img =
            NSWorkspace::sharedWorkspace().iconForFile(&objc2_foundation::NSString::from_str(path));
        let tiff = img.TIFFRepresentation()?;
        let reps = NSBitmapImageRep::imageRepsWithData(&tiff);
        let mut best: Option<(isize, objc2::rc::Retained<NSBitmapImageRep>)> = None;
        for rep in reps.iter() {
            let any: &AnyObject = rep.as_ref();
            let Some(bmp) = any.downcast_ref::<NSBitmapImageRep>() else {
                continue;
            };
            let w = bmp.pixelsWide();
            let better = match &best {
                None => true,
                Some((bw, _)) => {
                    (w >= px as isize && (*bw < px as isize || w < *bw))
                        || (*bw < px as isize && w > *bw)
                }
            };
            if better {
                best = Some((w, objc2::rc::Retained::from(bmp)));
            }
        }
        let (_, bmp) = best?;
        let data = unsafe {
            bmp.representationUsingType_properties(NSBitmapImageFileType::PNG, &NSDictionary::new())
        }?;
        Some(data.to_vec())
    })?;
    let img = image::load_from_memory_with_format(&png, image::ImageFormat::Png).ok()?;
    let img = if img.width() != px {
        img.resize(px, px, image::imageops::FilterType::Lanczos3)
    } else {
        img
    };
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

/// The camera notch on the built-in display, as fractions of the screen
/// width: (left edge, right edge).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Notch {
    pub left: f64,
    pub right: f64,
}

static NOTCH: OnceLock<Option<Notch>> = OnceLock::new();

/// Measure the notch on the menu-bar screen. Call from the main thread.
pub fn measure_notch() {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let found = autoreleasepool(|_| {
        let screens = NSScreen::screens(mtm);
        // The first screen is the one with the menu bar.
        let screen = screens.iter().next()?;
        let frame = screen.frame();
        if screen.safeAreaInsets().top <= 0.0 || frame.size.width <= 0.0 {
            return None;
        }
        let left = screen.auxiliaryTopLeftArea();
        let right = screen.auxiliaryTopRightArea();
        let l = (left.origin.x + left.size.width - frame.origin.x) / frame.size.width;
        let r = (right.origin.x - frame.origin.x) / frame.size.width;
        (r > l && l > 0.0 && r < 1.0).then_some(Notch { left: l, right: r })
    });
    let _ = NOTCH.set(found);
}

/// The notch measured at start-up, if this Mac has one.
pub fn notch() -> Option<Notch> {
    NOTCH.get().copied().flatten()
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
    use std::sync::atomic::{AtomicBool, Ordering};

    static APP: OnceLock<tauri::AppHandle> = OnceLock::new();
    static POWERING_OFF: AtomicBool = AtomicBool::new(false);
    const TERMINATE_CANCEL: usize = 0;
    const TERMINATE_NOW: usize = 1;

    type ShouldTerminate =
        unsafe extern "C-unwind" fn(*mut AnyObject, Sel, *mut AnyObject) -> usize;
    unsafe extern "C-unwind" fn should_terminate(
        _this: *mut AnyObject,
        _cmd: Sel,
        _sender: *mut AnyObject,
    ) -> usize {
        if POWERING_OFF.load(Ordering::SeqCst) {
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
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let nsapp = objc2_app_kit::NSApplication::sharedApplication(mtm);
    // SAFETY: plain runtime calls on the live shared application and its delegate.
    unsafe {
        let delegate: *mut AnyObject = objc2::msg_send![&*nsapp, delegate];
        if delegate.is_null() {
            crate::life::log("quit guard: no app delegate; Cmd+Q will quit");
            return;
        }
        let cls: &AnyClass = (*delegate).class();
        let imp: Imp =
            std::mem::transmute::<ShouldTerminate, Imp>(should_terminate as ShouldTerminate);
        let added = ffi::class_addMethod(
            cls as *const AnyClass as *mut AnyClass,
            objc2::sel!(applicationShouldTerminate:),
            imp,
            c"Q@:@".as_ptr(),
        )
        .as_bool();
        crate::life::log(&format!(
            "quit guard on {}: {}",
            cls.name().to_string_lossy(),
            if added { "on" } else { "class already had one" }
        ));

        let center: *mut AnyObject =
            objc2::msg_send![&*NSWorkspace::sharedWorkspace(), notificationCenter];
        let name = objc2_foundation::NSString::from_str("NSWorkspaceWillPowerOffNotification");
        let block = block2::RcBlock::new(|_note: *mut AnyObject| {
            POWERING_OFF.store(true, Ordering::SeqCst);
        });
        let nil: *mut AnyObject = std::ptr::null_mut();
        let observer: *mut AnyObject = objc2::msg_send![center, addObserverForName: &*name, object: nil, queue: nil, usingBlock: &*block];
        let _ = observer; // kept by the centre for the life of the app
    }
}
