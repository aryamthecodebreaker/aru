//! Pin on top for macOS, which lets no app float another app's window. While
//! something covers a pinned window, Aru shows a live copy of it, in the same
//! place and above everything else. Clicking the copy brings the real window
//! forward, and the copy goes. With the window in full view there is no copy
//! and nothing is captured.
//!
//! The pictures come from ScreenCaptureKit (macOS 12.3 and later, so it's
//! loaded by name: Aru runs on 11) and need the Screen Recording permission.
//! Each one goes to the screen as it is, without being copied or kept.

use std::cell::RefCell;
use std::collections::hash_map::{Entry, HashMap};
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use block2::RcBlock;
use objc2::rc::{autoreleasepool, Allocated, Retained};
use objc2::runtime::{AnyClass, AnyObject, Bool};
use objc2::{class, define_class, msg_send, AnyThread, DefinedClass, Encode, Encoding, MainThreadMarker, RefEncode};
use objc2_foundation::{NSObject, NSPoint, NSRect, NSSize, NSString};
use tauri::AppHandle;

use super::geom::Rect;
use super::{mac, over};

type Ref = *const c_void;

#[link(name = "CoreMedia", kind = "framework")]
extern "C" {
    fn CMSampleBufferGetImageBuffer(sample: Ref) -> Ref;
}
#[link(name = "CoreVideo", kind = "framework")]
extern "C" {
    fn CVPixelBufferGetIOSurface(pixels: Ref) -> Ref;
}
#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    fn CFRetain(cf: Ref) -> Ref;
    fn CFRelease(cf: Ref);
}
#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGPreflightScreenCaptureAccess() -> bool;
    fn CGRequestScreenCaptureAccess() -> bool;
}

#[repr(C)]
#[derive(Clone, Copy)]
struct CMTime {
    value: i64,
    timescale: i32,
    flags: u32,
    epoch: i64,
}
// SAFETY: CMTime as its header declares it.
unsafe impl Encode for CMTime {
    const ENCODING: Encoding = Encoding::Struct("?", &[Encoding::LongLong, Encoding::Int, Encoding::UInt, Encoding::LongLong]);
}

#[repr(C)]
struct OpaqueSample([u8; 0]);
// SAFETY: only ever a pointer to CoreMedia's own type.
unsafe impl RefEncode for OpaqueSample {
    const ENCODING_REF: Encoding = Encoding::Pointer(&Encoding::Struct("opaqueCMSampleBuffer", &[]));
}

/// One picture (an IOSurface), kept until it's shown.
struct Picture(Ref);
// SAFETY: IOSurfaces are made to be passed between threads and processes.
unsafe impl Send for Picture {}
impl Drop for Picture {
    fn drop(&mut self) {
        unsafe { CFRelease(self.0) }
    }
}

/// A capture under way.
struct Stream {
    stream: Retained<AnyObject>,
    /// The stream doesn't keep it.
    _out: Retained<Output>,
}
// SAFETY: SCStream may be started and stopped from any thread.
unsafe impl Send for Stream {}
impl Drop for Stream {
    fn drop(&mut self) {
        let done = RcBlock::new(|_err: *mut AnyObject| {});
        unsafe {
            let _: () = msg_send![&*self.stream, stopCaptureWithCompletionHandler: &*done];
        }
    }
}

struct Pin {
    handle: isize,
    number: u32,
    app: String,
    title: String,
    /// Tells this capture's pictures from an older one's.
    take: u64,
    stream: Option<Stream>,
    /// How big the capture is.
    size: (i32, i32),
    /// Where the copy is now, while it shows.
    shown: Option<Rect>,
    idle_since: Instant,
    /// Not before then: just clicked, or the capture failed.
    not_before: Instant,
    failures: u32,
    next: Option<Picture>,
}

static PINS: Mutex<Vec<Pin>> = Mutex::new(Vec::new());
/// Whether `watch` runs. Changed only while PINS is held.
static WATCHED: AtomicBool = AtomicBool::new(false);
static TAKES: AtomicU64 = AtomicU64::new(1);
static APP: OnceLock<AppHandle> = OnceLock::new();

/// How often the windows are looked at, only while something is pinned.
const LOOK: Duration = Duration::from_millis(100);
/// A capture goes on this long after the copy hides, for windows that swap places.
const LINGER: Duration = Duration::from_secs(3);

fn pins() -> std::sync::MutexGuard<'static, Vec<Pin>> {
    PINS.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn start(app: &AppHandle) {
    let _ = APP.set(app.clone());
}

fn on_main(f: impl FnOnce(MainThreadMarker) + Send + 'static) {
    if let Some(app) = APP.get() {
        let _ = app.run_on_main_thread(move || {
            if let Some(mtm) = MainThreadMarker::new() {
                autoreleasepool(|_| f(mtm));
            }
        });
    }
}

// ----------------------------------------------------------------- capture

struct From {
    number: u32,
    take: u64,
}

define_class!(
    // SAFETY: NSObject asks nothing of its subclasses.
    #[unsafe(super(NSObject))]
    #[name = "AruPinOutput"]
    #[ivars = From]
    struct Output;

    impl Output {
        #[unsafe(method(stream:didOutputSampleBuffer:ofType:))]
        fn picture(&self, _stream: *mut AnyObject, sample: *mut OpaqueSample, _kind: isize) {
            let me = self.ivars();
            // SAFETY: a live sample. Without a change it has no picture.
            let picture = unsafe {
                let pixels = CMSampleBufferGetImageBuffer(sample as Ref);
                let surface = if pixels.is_null() { pixels } else { CVPixelBufferGetIOSurface(pixels) };
                if surface.is_null() {
                    return;
                }
                Picture(CFRetain(surface))
            };
            let number = me.number;
            let waiting = {
                let mut all = pins();
                let Some(p) = all.iter_mut().find(|p| p.number == number && p.take == me.take) else { return };
                p.failures = 0;
                p.next.replace(picture).is_some()
            };
            if !waiting {
                on_main(move |_| show_picture(number));
            }
        }

        #[unsafe(method(stream:didStopWithError:))]
        fn stopped(&self, _stream: *mut AnyObject, err: *mut AnyObject) {
            // "Stop Sharing" in the menu bar.
            const BY_PERSON: isize = -3817;
            let code: isize = if err.is_null() { 0 } else { unsafe { msg_send![err, code] } };
            let me = self.ivars();
            if code == BY_PERSON {
                return unpin(me.number);
            }
            crate::life::log(&format!("pin on top: the capture stopped ({code})"));
            // Dropped outside the lock, and not on the stream's own thread.
            let old = pins().iter_mut().find(|p| p.number == me.number && p.take == me.take).and_then(|p| {
                p.failures += 1;
                p.not_before = Instant::now() + Duration::from_secs(2);
                p.stream.take()
            });
            std::thread::spawn(move || drop(old));
        }
    }
);

/// ScreenCaptureKit, on the versions of macOS that have it.
fn kit() -> bool {
    static KIT: OnceLock<bool> = OnceLock::new();
    *KIT.get_or_init(|| unsafe {
        let lib = libc::dlopen(c"/System/Library/Frameworks/ScreenCaptureKit.framework/ScreenCaptureKit".as_ptr(), libc::RTLD_LAZY);
        !lib.is_null() && AnyClass::get(c"SCStream").is_some()
    })
}

fn what_went_wrong(err: *mut AnyObject) -> String {
    let text: Option<Retained<NSString>> = if err.is_null() { None } else { unsafe { msg_send![err, localizedDescription] } };
    text.map_or_else(|| "macOS didn't share that window".into(), |t| t.to_string())
}

/// Something from a completion handler, to this thread.
struct Carried(Result<Retained<AnyObject>, String>);
// SAFETY: SCShareableContent never changes once made.
unsafe impl Send for Carried {}

fn capture(number: u32, take: u64, w: i32, h: i32) -> Result<Stream, String> {
    const WAIT: Duration = Duration::from_secs(5);
    let class = |name: &std::ffi::CStr| AnyClass::get(name).ok_or("This macOS can't do it");
    autoreleasepool(|_| unsafe {
        let (tx, rx) = mpsc::channel();
        let got = RcBlock::new(move |content: *mut AnyObject, err: *mut AnyObject| {
            let _ = tx.send(Carried(Retained::retain(content).ok_or_else(|| what_went_wrong(err))));
        });
        let _: () = msg_send![class(c"SCShareableContent")?, getShareableContentExcludingDesktopWindows: Bool::YES, onScreenWindowsOnly: Bool::NO, completionHandler: &*got];
        let content = rx.recv_timeout(WAIT).map_err(|_| "macOS didn't answer")?.0?;
        let windows: Retained<objc2_foundation::NSArray<AnyObject>> = msg_send![&*content, windows];
        let window = windows
            .iter()
            .find(|w| {
                let id: u32 = msg_send![&**w, windowID];
                id == number
            })
            .ok_or("That window has closed.")?;

        let filter: Allocated<AnyObject> = msg_send![class(c"SCContentFilter")?, alloc];
        let filter: Retained<AnyObject> = msg_send![filter, initWithDesktopIndependentWindow: &*window];

        let config: Retained<AnyObject> = msg_send![class(c"SCStreamConfiguration")?, new];
        let _: () = msg_send![&*config, setWidth: w.max(1) as usize];
        let _: () = msg_send![&*config, setHeight: h.max(1) as usize];
        // At most 30 pictures a second, and only when something changes.
        let _: () = msg_send![&*config, setMinimumFrameInterval: CMTime { value: 1, timescale: 30, flags: 1, epoch: 0 }];
        let _: () = msg_send![&*config, setShowsCursor: Bool::NO];
        // See-through where the window is: outside its round corners.
        let _: () = msg_send![&*config, setPixelFormat: u32::from_be_bytes(*b"BGRA")];
        let can: Bool = msg_send![&*config, respondsToSelector: objc2::sel!(setIgnoreShadowsSingleWindow:)];
        if can.as_bool() {
            let _: () = msg_send![&*config, setIgnoreShadowsSingleWindow: Bool::YES];
        }

        let out = Output::alloc().set_ivars(From { number, take });
        let out: Retained<Output> = msg_send![super(out), init];
        let stream: Allocated<AnyObject> = msg_send![class(c"SCStream")?, alloc];
        let stream: Retained<AnyObject> = msg_send![stream, initWithFilter: &*filter, configuration: &*config, delegate: &*out];
        let mut err: *mut AnyObject = std::ptr::null_mut();
        let queue: *mut AnyObject = std::ptr::null_mut();
        let added: Bool = msg_send![&*stream, addStreamOutput: &*out, type: 0isize, sampleHandlerQueue: queue, error: &mut err];
        if !added.as_bool() {
            return Err(what_went_wrong(err));
        }
        let (tx, rx) = mpsc::channel();
        let started = RcBlock::new(move |err: *mut AnyObject| {
            let _ = tx.send(if err.is_null() { Ok(()) } else { Err(what_went_wrong(err)) });
        });
        let _: () = msg_send![&*stream, startCaptureWithCompletionHandler: &*started];
        rx.recv_timeout(WAIT).map_err(|_| "macOS didn't answer")??;
        Ok(Stream { stream, _out: out })
    })
}

/// Start (or start again) a pinned window's capture. Waits for macOS.
fn begin(number: u32, size: (i32, i32)) -> Result<(), String> {
    let take = TAKES.fetch_add(1, Ordering::Relaxed);
    let old = {
        let mut all = pins();
        let Some(p) = all.iter_mut().find(|p| p.number == number) else { return Ok(()) };
        (p.take, p.size) = (take, size);
        p.stream.take()
    };
    drop(old);
    let scale = scale();
    let made = capture(number, take, size.0 * scale, size.1 * scale);
    // A new capture goes away again if the pin did meanwhile.
    let mut all = pins();
    let pin = all.iter_mut().find(|p| p.number == number && p.take == take);
    match (made, pin) {
        (Ok(s), Some(p)) => {
            p.idle_since = Instant::now();
            p.stream = Some(s);
            Ok(())
        }
        (Ok(s), None) => {
            drop(all);
            drop(s);
            Ok(())
        }
        (Err(e), pin) => {
            if let Some(p) = pin {
                p.failures += 1;
                p.not_before = Instant::now() + Duration::from_secs(2);
            }
            Err(e)
        }
    }
}

/// The sharpest screen's pixels per point, so a copy is never blurry.
fn scale() -> i32 {
    let (tx, rx) = mpsc::channel();
    on_main(move |mtm| {
        let most = objc2_app_kit::NSScreen::screens(mtm).iter().map(|s| s.backingScaleFactor()).fold(1.0, f64::max);
        let _ = tx.send(most.ceil() as i32);
    });
    rx.recv_timeout(Duration::from_secs(1)).unwrap_or(2).clamp(1, 3)
}

// -------------------------------------------------------------- the copies

struct Copy {
    panel: Retained<AnyObject>,
    layer: Retained<AnyObject>,
    pictured: bool,
}

thread_local! {
    /// By window number. Main thread only, like every window.
    static COPIES: RefCell<HashMap<u32, Copy>> = RefCell::new(HashMap::new());
}

struct Nothing;

define_class!(
    // SAFETY: NSView asks nothing of its subclasses.
    #[unsafe(super(objc2_app_kit::NSView))]
    #[name = "AruPinView"]
    #[ivars = Nothing]
    struct View;

    impl View {
        #[unsafe(method(acceptsFirstMouse:))]
        fn first_mouse(&self, _event: *mut AnyObject) -> Bool {
            Bool::YES
        }

        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, _event: *mut AnyObject) {
            let mine: *mut AnyObject = unsafe { msg_send![self, window] };
            let number = COPIES.with_borrow(|all| all.iter().find(|(_, c)| std::ptr::eq(&*c.panel, mine)).map(|(n, _)| *n));
            if let Some(number) = number {
                clicked(number);
            }
        }
    }
);

fn make_copy() -> Option<Copy> {
    const BORDERLESS_NOT_ACTIVATING: usize = 1 << 7;
    const BUFFERED: usize = 2;
    const FLOATING: isize = 3;
    // On every Space, still in Mission Control, out of Cmd+`, over full screen.
    const EVERYWHERE: usize = 1 | 1 << 4 | 1 << 6 | 1 << 8;
    const NO_ANIMATION: isize = 2;
    let mtm = MainThreadMarker::new()?;
    let frame = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(100.0, 100.0));
    // SAFETY: plain AppKit calls on the main thread, on objects made here.
    unsafe {
        let panel: Allocated<AnyObject> = msg_send![class!(NSPanel), alloc];
        let panel: Retained<AnyObject> = msg_send![panel, initWithContentRect: frame, styleMask: BORDERLESS_NOT_ACTIVATING, backing: BUFFERED, defer: Bool::NO];
        let _: () = msg_send![&*panel, setReleasedWhenClosed: Bool::NO];
        let _: () = msg_send![&*panel, setLevel: FLOATING];
        let _: () = msg_send![&*panel, setCollectionBehavior: EVERYWHERE];
        let _: () = msg_send![&*panel, setAnimationBehavior: NO_ANIMATION];
        let _: () = msg_send![&*panel, setHidesOnDeactivate: Bool::NO];
        let _: () = msg_send![&*panel, setOpaque: Bool::NO];
        let clear: Retained<AnyObject> = msg_send![class!(NSColor), clearColor];
        let _: () = msg_send![&*panel, setBackgroundColor: &*clear];
        let _: () = msg_send![&*panel, setHasShadow: Bool::YES];
        let _: () = msg_send![&*panel, setTitle: &*NSString::from_str("Aru pin")];
        let view = mtm.alloc::<View>().set_ivars(Nothing);
        let view: Retained<View> = msg_send![super(view), initWithFrame: frame];
        let _: () = msg_send![&*view, setWantsLayer: Bool::YES];
        let layer: Option<Retained<AnyObject>> = msg_send![&*view, layer];
        let layer = layer?;
        let _: () = msg_send![&*layer, setContentsGravity: &*NSString::from_str("resize")];
        let _: () = msg_send![&*panel, setContentView: &*view];
        Some(Copy { panel, layer, pictured: false })
    }
}

fn copy_of(all: &mut HashMap<u32, Copy>, number: u32) -> Option<&mut Copy> {
    Some(match all.entry(number) {
        Entry::Occupied(c) => c.into_mut(),
        Entry::Vacant(e) => e.insert(make_copy()?),
    })
}

/// Put a window's copy at `at`, or away. Main thread.
fn place(number: u32, at: Option<Rect>, mtm: MainThreadMarker) {
    COPIES.with_borrow_mut(|all| {
        let Some(at) = at else {
            if let Some(c) = all.get(&number) {
                let _: () = unsafe { msg_send![&*c.panel, orderOut: std::ptr::null_mut::<AnyObject>()] };
            }
            return;
        };
        let Some(c) = copy_of(all, number) else { return };
        // AppKit counts from the bottom of the main screen.
        let Some(main_h) = objc2_app_kit::NSScreen::screens(mtm).iter().next().map(|s| s.frame().size.height) else { return };
        let frame = NSRect::new(NSPoint::new(at.x.into(), main_h - f64::from(at.y + at.h)), NSSize::new(at.w.into(), at.h.into()));
        unsafe {
            let _: () = msg_send![&*c.panel, setFrame: frame, display: Bool::YES];
            // The first picture shows it.
            if c.pictured {
                let _: () = msg_send![&*c.panel, orderFrontRegardless];
            }
        }
    });
}

fn show_picture(number: u32) {
    let (picture, showing) = {
        let mut all = pins();
        let Some(p) = all.iter_mut().find(|p| p.number == number) else { return };
        let Some(picture) = p.next.take() else { return };
        (picture, p.shown.is_some())
    };
    COPIES.with_borrow_mut(|all| {
        let Some(c) = copy_of(all, number) else { return };
        // SAFETY: a layer takes an IOSurface as its contents, and keeps it.
        unsafe {
            let _: () = msg_send![class!(CATransaction), begin];
            let _: () = msg_send![class!(CATransaction), setDisableActions: Bool::YES];
            let _: () = msg_send![&*c.layer, setContents: picture.0 as *mut AnyObject];
            let _: () = msg_send![class!(CATransaction), commit];
            if !c.pictured {
                c.pictured = true;
                if showing {
                    let _: () = msg_send![&*c.panel, orderFrontRegardless];
                }
            }
            // It follows the window's round corners.
            let _: () = msg_send![&*c.panel, invalidateShadow];
        }
    });
}

fn clicked(number: u32) {
    let handle = {
        let mut all = pins();
        let Some(p) = all.iter_mut().find(|p| p.number == number) else { return };
        p.shown = None;
        // Time for the real one to come forward.
        p.not_before = Instant::now() + Duration::from_millis(700);
        p.handle
    };
    COPIES.with_borrow(|all| {
        if let Some(c) = all.get(&number) {
            let _: () = unsafe { msg_send![&*c.panel, orderOut: std::ptr::null_mut::<AnyObject>()] };
        }
    });
    std::thread::spawn(move || mac::come_forward(handle));
}

// ----------------------------------------------------------------- the pins

fn unpin(number: u32) {
    let old: Vec<Pin> = {
        let mut all = pins();
        let (gone, stay) = std::mem::take(&mut *all).into_iter().partition(|p| p.number == number);
        *all = stay;
        gone
    };
    // (Not on the stream's own thread, which may be the one calling.)
    std::thread::spawn(move || drop(old));
    on_main(move |_| {
        if let Some(c) = COPIES.with_borrow_mut(|all| all.remove(&number)) {
            let _: () = unsafe { msg_send![&*c.panel, close] };
        }
    });
}

/// Looks at the windows while any is pinned, then ends.
fn watch() {
    enum Todo {
        Start((i32, i32)),
        Stop,
        Unpin,
    }
    loop {
        std::thread::sleep(LOOK);
        {
            let all = pins();
            if all.is_empty() {
                WATCHED.store(false, Ordering::SeqCst);
                return;
            }
        }
        let stack = autoreleasepool(|_| mac::stack());
        let now = Instant::now();
        let mut todo = Vec::new();
        for p in pins().iter_mut() {
            if !stack.iter().any(|w| w.number == p.number) && !mac::is_open(p.number) || p.failures > 5 {
                todo.push((p.number, Todo::Unpin));
                continue;
            }
            let at = over::needed(&stack, p.number).filter(|_| now >= p.not_before);
            if at != p.shown {
                p.shown = at;
                let number = p.number;
                on_main(move |mtm| place(number, at, mtm));
            }
            match at {
                Some(r) => {
                    p.idle_since = now;
                    if p.stream.is_none() || p.size != (r.w, r.h) {
                        todo.push((p.number, Todo::Start((r.w, r.h))));
                    }
                }
                None if p.stream.is_some() && now.duration_since(p.idle_since) > LINGER => todo.push((p.number, Todo::Stop)),
                None => {}
            }
        }
        for (number, what) in todo {
            match what {
                Todo::Unpin => unpin(number),
                Todo::Stop => drop(pins().iter_mut().find(|p| p.number == number).and_then(|p| p.stream.take())),
                Todo::Start(size) => {
                    if let Err(e) = begin(number, size) {
                        crate::life::log(&format!("pin on top: {e}"));
                    }
                }
            }
        }
    }
}

/// What's pinned: (handle, app, title).
pub fn pinned() -> Vec<(isize, String, String)> {
    pins().iter().map(|p| (p.handle, p.app.clone(), p.title.clone())).collect()
}

/// Err: what to say when macOS doesn't let Aru see other apps' windows.
pub fn screen_access() -> Result<(), String> {
    if !unsafe { CGPreflightScreenCaptureAccess() } && !unsafe { CGRequestScreenCaptureAccess() } {
        mac::open_privacy("Privacy_ScreenCapture");
        return Err("Allow Aru under System Settings > Privacy & Security > Screen Recording, then quit Aru and open it again.".into());
    }
    Ok(())
}

/// Pin a window, or let it go. True when it's pinned now.
pub fn toggle(handle: isize, app: &str, title: &str, rect: Rect) -> Result<bool, String> {
    let (_, number) = mac::parts(handle);
    if pins().iter().any(|p| p.number == number) {
        unpin(number);
        return Ok(false);
    }
    if !kit() {
        return Err("Pinning needs macOS 12.3 or later.".into());
    }
    screen_access()?;
    pins().push(Pin {
        handle,
        number,
        app: app.into(),
        title: title.into(),
        take: 0,
        stream: None,
        size: (0, 0),
        shown: None,
        idle_since: Instant::now(),
        not_before: Instant::now(),
        failures: 0,
        next: None,
    });
    // Now, so that a "no" from macOS is said here, and the copy is ready.
    if let Err(e) = begin(number, (rect.w, rect.h)) {
        unpin(number);
        return Err(e);
    }
    let all = pins();
    if !all.is_empty() && !WATCHED.swap(true, Ordering::SeqCst) {
        let _ = std::thread::Builder::new().name("aru-pins".into()).spawn(watch);
    }
    Ok(true)
}
