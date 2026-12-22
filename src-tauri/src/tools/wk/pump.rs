//! A thread that owns Windows hooks or shortcuts and pumps messages for them,
//! as Windows requires. Starting and stopping is safe from any thread and as
//! fast as you like: there is never a second copy, and a stop is never missed.

use std::sync::mpsc::channel;
use std::sync::{Mutex, MutexGuard};
use std::thread::JoinHandle;

use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::WindowsAndMessaging::{DispatchMessageW, GetMessageW, PeekMessageW, PostThreadMessageW, TranslateMessage, MSG, PM_NOREMOVE, WM_QUIT};

pub struct Pump {
    name: &'static str,
    live: Mutex<Option<(u32, JoinHandle<()>)>>,
}

impl Pump {
    pub const fn new(name: &'static str) -> Self {
        Pump { name, live: Mutex::new(None) }
    }

    fn live(&self) -> MutexGuard<'_, Option<(u32, JoinHandle<()>)>> {
        let mut g = self.live.lock().unwrap_or_else(|e| e.into_inner());
        if g.as_ref().is_some_and(|(_, t)| t.is_finished()) {
            *g = None;
        }
        g
    }

    /// Start the thread unless it's running. On it, `begin` sets things up
    /// (None = refused), `on` sees every message (true = handled), and `end`
    /// undoes `begin`. Returns once `begin` has run: whether the thread is up.
    pub fn start<T: 'static>(&self, begin: fn() -> Option<T>, on: fn(&MSG) -> bool, end: fn(T)) -> bool {
        let mut live = self.live();
        if live.is_some() {
            return true;
        }
        let (tx, rx) = channel();
        let thread = std::thread::Builder::new().name(self.name.into()).spawn(move || {
            let mut msg = MSG::default();
            // SAFETY: plain message calls on this thread's own queue. The first
            // one creates the queue, so a stop sent straight away isn't lost.
            let tid = unsafe {
                let _ = PeekMessageW(&mut msg, None, 0, 0, PM_NOREMOVE);
                GetCurrentThreadId()
            };
            let Some(held) = begin() else { return };
            let _ = tx.send(tid);
            // SAFETY: as above. -1 is an error, not a message.
            unsafe {
                while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
                    if !on(&msg) {
                        let _ = TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }
                }
            }
            end(held);
        });
        // Fails when `begin` refused, as that drops `tx`.
        match (thread, rx.recv()) {
            (Ok(t), Ok(tid)) => {
                *live = Some((tid, t));
                true
            }
            _ => false,
        }
    }

    /// Ask the thread to finish. It cleans up by itself, soon after.
    pub fn stop(&self) {
        if let Some((tid, _)) = self.live().take() {
            send(tid, WM_QUIT);
        }
    }

    /// Send the thread a message for its `on`. False if it isn't running.
    pub fn post(&self, message: u32) -> bool {
        self.live().as_ref().is_some_and(|(tid, _)| send(*tid, message))
    }

    pub fn running(&self) -> bool {
        self.live().is_some()
    }
}

fn send(tid: u32, message: u32) -> bool {
    // SAFETY: posts a message without pointers; a finished thread just refuses it.
    unsafe { PostThreadMessageW(tid, message, WPARAM(0), LPARAM(0)) }.is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicI32, Ordering::SeqCst};
    use std::time::{Duration, Instant};

    static UP: AtomicI32 = AtomicI32::new(0);
    static SEEN: AtomicI32 = AtomicI32::new(0);

    fn soon(what: impl Fn() -> bool) {
        let t = Instant::now();
        while !what() {
            assert!(t.elapsed() < Duration::from_secs(5), "timed out");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn never_two_and_never_missed() {
        static P: Pump = Pump::new("aru-pump-test");
        let start = || {
            P.start(
                || Some(UP.fetch_add(1, SeqCst)),
                |m| {
                    SEEN.fetch_add(i32::from(m.message == 0x8001), SeqCst);
                    m.message == 0x8001
                },
                |_| assert!(UP.fetch_sub(1, SeqCst) > 0),
            )
        };
        // Many at once still make one.
        std::thread::scope(|s| (0..8).for_each(|_| drop(s.spawn(start))));
        assert_eq!(UP.load(SeqCst), 1);
        assert!(P.running() && P.post(0x8001));
        soon(|| SEEN.load(SeqCst) == 1);
        // On and straight off again, over and over, leaves nothing behind.
        for _ in 0..50 {
            P.stop();
            assert!(!P.running() && !P.post(0x8001));
            assert!(start());
        }
        P.stop();
        soon(|| UP.load(SeqCst) == 0);
    }

    #[test]
    fn refused_setup_is_reported() {
        static P: Pump = Pump::new("aru-pump-refused");
        assert!(!P.start(|| None::<()>, |_| false, |_| ()));
        assert!(!P.running());
    }
}
