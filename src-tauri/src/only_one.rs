//! One Aru at a time where there is no D-Bus session.
//!
//! The single-instance plugin asks the session bus whether Aru runs already.
//! A window manager started with plain `startx` (common on Void, Gentoo and
//! Arch) has no such bus: every launch was one more Aru, each with a notch.
//! There a lock in the data folder tells, and a socket beside it passes on
//! what the second copy was asked to do.

use std::io::{Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
use std::sync::Mutex;
use std::time::Duration;

/// Held while this is the one Aru.
static LOCK: Mutex<Option<std::fs::File>> = Mutex::new(None);

pub enum Turn {
    /// This is the only one. The listener hears from later copies.
    First(Option<UnixListener>),
    /// Another runs, and was told.
    Told,
}

fn has_bus() -> bool {
    zbus::blocking::Connection::session().is_ok()
}

/// None where the plugin looks after it.
pub fn turn(args: &[String]) -> Option<Turn> {
    if has_bus() {
        return None;
    }
    let dir = crate::life::data_dir()?;
    // Two sessions of one person each have their own, as with a bus.
    let screen: String = std::env::var("DISPLAY").unwrap_or_default().chars().map(|c| if c.is_alphanumeric() { c } else { '-' }).collect();
    std::fs::create_dir_all(&dir).ok()?;
    Some(turn_in(&dir, &screen, args, 25))
}

fn turn_in(dir: &Path, screen: &str, args: &[String], tries: u32) -> Turn {
    let (lock, socket) = (dir.join(format!("running{screen}.lock")), dir.join(format!("running{screen}.sock")));
    // A folder that can't be locked shouldn't keep Aru from starting.
    let Ok(file) = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(lock) else { return Turn::First(None) };
    for _ in 0..tries.max(1) {
        // SAFETY: a query about a file that is open here.
        if unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } == 0 {
            let _ = std::fs::remove_file(&socket);
            *LOCK.lock().unwrap_or_else(|e| e.into_inner()) = Some(file);
            return Turn::First(UnixListener::bind(&socket).ok());
        }
        // No answer: it is still starting, or ending to make room for this one.
        if tell(&socket, args) {
            return Turn::Told;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    Turn::Told
}

fn tell(socket: &Path, args: &[String]) -> bool {
    let Ok(mut s) = UnixStream::connect(socket) else { return false };
    let _ = s.set_read_timeout(Some(Duration::from_secs(2)));
    let _ = s.write_all(args.join("\0").as_bytes());
    let _ = s.shutdown(std::net::Shutdown::Write);
    let mut answer = [0; 2];
    s.read_exact(&mut answer).is_ok()
}

/// Hear from later copies, on a thread of its own.
pub fn listen(from: UnixListener, heard: impl Fn(Vec<String>) + Send + 'static) {
    std::thread::spawn(move || {
        for mut s in from.incoming().flatten() {
            // On its way out: the new copy takes over instead.
            if LOCK.lock().unwrap_or_else(|e| e.into_inner()).is_none() {
                return;
            }
            let _ = s.set_read_timeout(Some(Duration::from_secs(1)));
            let mut said = String::new();
            if (&mut s).take(64 * 1024).read_to_string(&mut said).is_ok() {
                let _ = s.write_all(b"ok");
                heard(said.split('\0').map(str::to_string).collect());
            }
        }
    });
}

/// Aru is ending: the next one (after an update, at once) may start.
pub fn done() {
    LOCK.lock().unwrap_or_else(|e| e.into_inner()).take();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_second_copy_tells_the_first_and_the_next_one_takes_over() {
        let dir = std::env::temp_dir().join(format!("aru-one-{}", rand::random::<u64>()));
        std::fs::create_dir(&dir).unwrap();
        let args = |a: &str| vec!["aru".to_string(), a.to_string()];
        let Turn::First(Some(listener)) = turn_in(&dir, "-0", &args(""), 1) else { panic!("the first is the one") };
        let (tx, rx) = std::sync::mpsc::channel();
        listen(listener, move |a| tx.send(a).unwrap());
        assert!(matches!(turn_in(&dir, "-0", &args("--command-bar"), 1), Turn::Told));
        assert_eq!(rx.recv_timeout(Duration::from_secs(2)).unwrap(), args("--command-bar"));
        done();
        assert!(matches!(turn_in(&dir, "-0", &args(""), 1), Turn::First(Some(_))));
        done();
        std::fs::remove_dir_all(dir).unwrap();
    }
}
