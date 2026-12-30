//! Dragging a file out of the Shelf into a folder or another app.
//!
//! Every system is asked for a copy and nothing else, so the file itself is
//! never moved or removed, whatever it is dropped on.
//!
//! The `drag` crate does this too, but it writes Linux paths without escaping
//! them (a space or a # breaks the drop), can panic on a file that has just
//! gone, and brings a second copy of the `windows` crate.

use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;

use tauri::{AppHandle, Manager, WebviewWindow};

use crate::notch::NotchState;

/// Told once, when the drag is over: Ok however it ended, or why it couldn't start.
type Done = Box<dyn FnOnce(Result<(), String>) + Send>;

const NO_START: &str = "Couldn't start dragging that file.";

fn there(path: &str) -> Result<PathBuf, String> {
    let p = Path::new(path);
    if !p.is_absolute() || !p.exists() {
        return Err("That file is no longer there.".into());
    }
    Ok(p.to_path_buf())
}

/// Keeps the board open for as long as it lives.
struct Carrying(AppHandle);

impl Carrying {
    fn new(app: &AppHandle) -> Option<Self> {
        let was = app.state::<NotchState>().carrying.swap(true, Ordering::SeqCst);
        (!was).then(|| Carrying(app.clone()))
    }
}

impl Drop for Carrying {
    fn drop(&mut self) {
        self.0.state::<NotchState>().carrying.store(false, Ordering::SeqCst);
    }
}

/// Drag `path` from under the pointer, with the button already down. Returns
/// when it has been let go.
pub async fn run(w: WebviewWindow, path: String) -> Result<(), String> {
    let file = there(&path)?;
    let app = w.app_handle().clone();
    let Some(carrying) = Carrying::new(&app) else { return Ok(()) };
    let (tx, rx) = tokio::sync::oneshot::channel();
    let done: Done = Box::new(move |r| {
        let _ = tx.send(r);
    });
    app.run_on_main_thread(move || start(&w, file, done)).map_err(|e| e.to_string())?;
    let r = rx.await.unwrap_or_else(|_| Err(NO_START.into()));
    drop(carrying);
    r
}

/// Windows runs the whole drag inside one call, so it gets a thread of its
/// own: on the main thread, the notch would stand still until the drop.
#[cfg(windows)]
fn start(_w: &WebviewWindow, file: PathBuf, done: Done) {
    use windows::Win32::System::Threading::GetCurrentThreadId;
    // SAFETY: no arguments. (On the main thread.)
    let main = unsafe { GetCurrentThreadId() };
    let _ = std::thread::Builder::new().name("aru-drag-out".into()).spawn(move || {
        done(windows_drag(main, &file).map_err(|e| {
            crate::life::log(&format!("shelf: a drag didn't start: {e}"));
            NO_START.into()
        }))
    });
}

#[cfg(windows)]
fn windows_drag(main: u32, file: &Path) -> windows::core::Result<()> {
    use windows::core::HSTRING;
    use windows::Win32::System::Com::IDataObject;
    use windows::Win32::System::Ole::{OleInitialize, OleUninitialize, DROPEFFECT_COPY};
    use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
    use windows::Win32::UI::Shell::{BHID_DataObject, IShellItem, SHCreateItemFromParsingName, SHDoDragDrop};

    struct Ole;
    impl Drop for Ole {
        fn drop(&mut self) {
            // SAFETY: made only after OleInitialize worked on this thread.
            unsafe { OleUninitialize() }
        }
    }
    // SAFETY: plain calls on a thread of our own; `_ole` outlives the objects.
    unsafe {
        OleInitialize(None)?;
        let _ole = Ole;
        let item: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(file.as_os_str()), None)?;
        let data: IDataObject = item.BindToHandler(None, &BHID_DataObject)?;
        // The press went to the notch's thread: share its view of the button,
        // or this thread would see it as up and drop at once.
        let me = GetCurrentThreadId();
        let _ = AttachThreadInput(me, main, true);
        let r = SHDoDragDrop(None, &data, None, DROPEFFECT_COPY);
        let _ = AttachThreadInput(me, main, false);
        r.map(|_| ())
    }
}

#[cfg(target_os = "macos")]
fn start(w: &WebviewWindow, file: PathBuf, done: Done) {
    let r = w.ns_window().map_err(|e| e.to_string()).and_then(|win| mac::begin(win.cast(), &file));
    match r {
        // The source tells it when the drag ends.
        Ok(source) => source.when_done(done),
        Err(e) => {
            crate::life::log(&format!("shelf: a drag didn't start: {e}"));
            done(Err(NO_START.into()));
        }
    }
}

#[cfg(target_os = "macos")]
mod mac {
    use std::cell::Cell;
    use std::path::Path;

    use objc2::rc::Retained;
    use objc2::runtime::{NSObject, NSObjectProtocol, ProtocolObject};
    use objc2::{define_class, msg_send, AnyThread, DefinedClass, MainThreadMarker, MainThreadOnly};
    use objc2_app_kit::{
        NSApplication, NSDragOperation, NSDraggingContext, NSDraggingItem, NSDraggingSession, NSDraggingSource, NSEvent, NSEventModifierFlags,
        NSEventType, NSView, NSWindow, NSWorkspace,
    };
    use objc2_foundation::{NSArray, NSPoint, NSRect, NSSize, NSString, NSURL};

    pub struct Kept {
        done: Cell<Option<super::Done>>,
        page: Retained<NSView>,
        /// Where the drag began, in the window.
        at: NSPoint,
    }

    /// A mouse event of our own at a spot in the window.
    fn mouse(kind: NSEventType, at: NSPoint, win: &NSWindow, mtm: MainThreadMarker) -> Option<Retained<NSEvent>> {
        let when = NSApplication::sharedApplication(mtm).currentEvent().map_or(0.0, |e| e.timestamp());
        NSEvent::mouseEventWithType_location_modifierFlags_timestamp_windowNumber_context_eventNumber_clickCount_pressure(
            kind,
            at,
            NSEventModifierFlags::empty(),
            when,
            win.windowNumber(),
            None,
            0,
            1,
            1.0,
        )
    }

    define_class!(
        // SAFETY: NSObject has no subclassing rules, and no Drop here.
        #[unsafe(super(NSObject))]
        #[thread_kind = MainThreadOnly]
        #[name = "AruShelfDrag"]
        #[ivars = Kept]
        pub struct Source;

        unsafe impl NSObjectProtocol for Source {}

        unsafe impl NSDraggingSource for Source {
            #[unsafe(method(draggingSession:sourceOperationMaskForDraggingContext:))]
            fn allowed(&self, _session: &NSDraggingSession, _context: NSDraggingContext) -> NSDragOperation {
                NSDragOperation::Copy
            }

            #[unsafe(method(draggingSession:endedAtPoint:operation:))]
            fn ended(&self, _session: &NSDraggingSession, _at: NSPoint, _operation: NSDragOperation) {
                // The drag swallowed the button going up. Until the page hears of
                // it, it takes the next press for a second button, not a new one.
                let kept = self.ivars();
                let up = kept.page.window().and_then(|win| mouse(NSEventType::LeftMouseUp, kept.at, &win, self.mtm()));
                if let Some(up) = up {
                    kept.page.mouseUp(&up);
                }
                if let Some(done) = kept.done.take() {
                    done(Ok(()));
                }
            }
        }
    );

    impl Source {
        pub fn when_done(&self, done: super::Done) {
            self.ivars().done.set(Some(done));
        }
    }

    pub fn begin(win: *mut NSWindow, file: &Path) -> Result<Retained<Source>, String> {
        let mtm = MainThreadMarker::new().ok_or("not on the main thread")?;
        // SAFETY: Tauri's window, alive while this runs on the main thread.
        let win = unsafe { win.as_ref() }.ok_or("no window")?;
        let view = win.contentView().ok_or("no view")?;
        let path = NSString::from_str(file.to_str().ok_or("a path that isn't text")?);
        let url = NSURL::fileURLWithPath(&path);
        let icon = NSWorkspace::sharedWorkspace().iconForFile(&path);
        let at = win.mouseLocationOutsideOfEventStream();
        let item = NSDraggingItem::initWithPasteboardWriter(NSDraggingItem::alloc(), ProtocolObject::from_ref(&*url));
        let frame = NSRect::new(NSPoint::new(at.x - 16.0, at.y - 16.0), NSSize::new(32.0, 32.0));
        // SAFETY: an image is one of the contents it takes.
        unsafe { item.setDraggingFrame_contents(frame, Some(&icon)) };
        // The page's own press is over by the time this runs, so AppKit is
        // given one like it.
        let press = mouse(NSEventType::LeftMouseDragged, at, win, mtm).ok_or("no mouse event")?;
        // The page itself, inside the window's view.
        let page = view.hitTest(at).unwrap_or(view.clone());
        let source = Source::alloc(mtm).set_ivars(Kept { done: Cell::new(None), page, at });
        // SAFETY: NSObject's plain init.
        let source: Retained<Source> = unsafe { msg_send![super(source), init] };
        view.beginDraggingSessionWithItems_event_source(&NSArray::from_retained_slice(&[item]), &press, ProtocolObject::from_ref(&*source));
        Ok(source)
    }
}

#[cfg(target_os = "linux")]
fn start(w: &WebviewWindow, file: PathBuf, done: Done) {
    if let Err(e) = linux_drag(w, &file, done) {
        crate::life::log(&format!("shelf: a drag didn't start: {e}"));
    }
}

/// On an error `done` is dropped, which counts as not started.
#[cfg(target_os = "linux")]
fn linux_drag(w: &WebviewWindow, file: &Path, done: Done) -> Result<(), String> {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    use gtk::gdk::DragAction;
    use gtk::glib::{self, SignalHandlerId};
    use gtk::prelude::*;

    let win = w.gtk_window().map_err(|e| e.to_string())?;
    let uri = glib::filename_to_uri(file, None).map_err(|e| e.to_string())?;
    let targets = gtk::TargetList::new(&[]);
    targets.add_uri_targets(0);
    let ids: Rc<RefCell<Vec<SignalHandlerId>>> = Rc::default();
    let give = win.connect_drag_data_get(move |_, _, data, _, _| {
        data.set_uris(&[uri.as_str()]);
    });
    // Comes last, after the file has been handed over or nobody took it.
    let done = Cell::new(Some(done));
    let mine = ids.clone();
    let end = win.connect_drag_end(move |win, _| {
        for id in mine.borrow_mut().drain(..) {
            win.disconnect(id);
        }
        if let Some(done) = done.take() {
            done(Ok(()));
        }
    });
    ids.borrow_mut().extend([give, end]);
    let begun = win.drag_begin_with_coordinates(&targets, DragAction::COPY, 1, None, -1, -1);
    let Some(drag) = begun else {
        for id in ids.borrow_mut().drain(..) {
            win.disconnect(id);
        }
        return Err("GTK refused".into());
    };
    drag.drag_set_icon_name(if file.is_dir() { "folder" } else { "text-x-generic" }, 8, 8);
    Ok(())
}

#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
fn start(_w: &WebviewWindow, _file: PathBuf, _done: Done) {}

#[cfg(test)]
mod tests {
    use super::there;

    #[test]
    fn a_missing_file_says_so() {
        let here = std::env::current_exe().unwrap();
        assert!(there(here.to_str().unwrap()).is_ok());
        assert_eq!(there(here.with_file_name("gone.txt").to_str().unwrap()).unwrap_err(), "That file is no longer there.");
        assert!(there("Cargo.toml").is_err(), "only a full path means the same file everywhere");
    }
}
