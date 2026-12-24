//! Share mouse and keyboard: use one mouse and keyboard across your computers.
//! Called from the UI as `api.tool("share-mouse", action, args)`. Owner: "Build window and keyboard tools".
//!
//! Two PCs running Aru on the same network, set up with the same pairing
//! code. Push the pointer off the edge that faces the other PC and your mouse
//! and keyboard drive that PC; push it back off the far edge and they're
//! yours again. Copied text follows you across. Everything stays on your
//! network: the PCs talk directly (TCP 47811, found with a UDP broadcast on
//! 47812), encrypted with ChaCha20-Poly1305 under a key made from the code.
//! Ctrl+Alt+Home always takes the mouse back. Windows only.
//!
//! Settings: `tool.share-mouse.on`, `.code`, `.peer` (address of the other
//! PC; empty = wait to be found), `.side` (where the other PC is: left,
//! right, above, below), `.clipboard` ("0" = don't share copied text).

#![cfg_attr(not(windows), allow(dead_code))]

use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{IpAddr, SocketAddr, TcpStream, UdpSocket};
use std::sync::atomic::{AtomicU64, AtomicU8, Ordering};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use rand::Rng;
use ring::aead::{Aad, LessSafeKey, Nonce, UnboundKey, CHACHA20_POLY1305};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use tauri::{AppHandle, Emitter};

use super::wk;

pub const PORT: u16 = 47811;
pub const FIND_PORT: u16 = 47812;
/// Link version. 2 stretches the code and makes the caller prove it first.
const MAGIC: &[u8; 4] = b"ARU2";
const MAX_FRAME: usize = 2 * 1024 * 1024;
/// Until the other side has proved it knows the code: enough for a Hello.
const MAX_HELLO: usize = 4 * 1024;
/// Computers in the "found" list, and connections being checked at once.
const MAX_FOUND: usize = 32;
const MAX_CHECKING: usize = 4;
/// How many of those one computer may hold.
const MAX_EACH: usize = 2;
/// Proving the code takes no longer than this, however slowly bytes come.
const PROVE_WITHIN: Duration = Duration::from_secs(5);
/// Wrong codes from one computer before it has to wait, and the longest wait.
const FREE_TRIES: u32 = 5;
const LONGEST_WAIT: u64 = 10;

const WRONG: &str = "The pairing codes don't match. Type the same code on both computers.";
const OTHER_VERSION: &str = "The other computer has a different version of Aru. Update Aru on both.";
const NO_ANSWER: &str = "The other computer didn't answer like Aru";

// ------------------------------------------------------------- the link

/// A fresh pairing code: 8 letters and digits people can't misread.
pub fn new_code() -> String {
    const ABC: &[u8] = b"ABCDEFGHJKMNPQRSTUVWXYZ23456789";
    let mut r = rand::thread_rng();
    let s: String = (0..8).map(|_| ABC[r.gen_range(0..ABC.len())] as char).collect();
    format!("{}-{}", &s[..4], &s[4..])
}

/// Codes match however they're typed: case, spaces and dashes don't count.
pub fn normal_code(code: &str) -> String {
    code.chars().filter(|c| c.is_ascii_alphanumeric()).map(|c| c.to_ascii_uppercase()).collect()
}

/// One direction's key and message counter.
pub struct Half {
    key: LessSafeKey,
    n: u64,
}

impl Half {
    fn nonce(&mut self) -> Nonce {
        let mut b = [0u8; 12];
        b[..8].copy_from_slice(&self.n.to_le_bytes());
        self.n += 1;
        Nonce::assume_unique_for_key(b)
    }
    pub fn seal(&mut self, plain: &[u8]) -> Vec<u8> {
        let mut buf = plain.to_vec();
        let nonce = self.nonce();
        // Sealing only fails for absurd lengths (> 256 GB).
        let _ = self.key.seal_in_place_append_tag(nonce, Aad::empty(), &mut buf);
        buf
    }
    pub fn open(&mut self, data: &[u8]) -> Option<Vec<u8>> {
        let mut buf = data.to_vec();
        let nonce = self.nonce();
        let plain = self.key.open_in_place(nonce, Aad::empty(), &mut buf).ok()?;
        Some(plain.to_vec())
    }
}

fn half(material: &[u8], label: &[u8]) -> Half {
    let k: [u8; 32] = Sha256::new().chain_update(material).chain_update(label).finalize().into();
    // A 32-byte key is always valid for ChaCha20-Poly1305.
    let key = LessSafeKey::new(UnboundKey::new(&CHACHA20_POLY1305, &k).expect("32-byte key"));
    Half { key, n: 0 }
}

/// The code made slow to guess: about a fifth of a second a try. Kept for the
/// code in use, so connecting again costs nothing.
fn stretched(code: &str) -> [u8; 32] {
    static LAST: Mutex<Option<(String, [u8; 32])>> = Mutex::new(None);
    let code = normal_code(code);
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, k)) = last.as_ref().filter(|(c, _)| *c == code) {
        return *k;
    }
    let mut k = [0u8; 32];
    // Fewer in tests, where unoptimised code would run into the link's timeouts.
    let rounds = std::num::NonZeroU32::new(if cfg!(test) { 1_000 } else { 600_000 }).expect("not zero");
    ring::pbkdf2::derive(ring::pbkdf2::PBKDF2_HMAC_SHA256, rounds, b"aru share-mouse v2", code.as_bytes(), &mut k);
    *last = Some((code, k));
    k
}

/// (sending half, receiving half) for one side of a link. Both sides mix
/// the code with both random hellos, so every connection gets new keys.
pub fn derive(code: &str, dialer_nonce: &[u8; 16], listener_nonce: &[u8; 16], i_dialed: bool) -> (Half, Half) {
    let material: Vec<u8> = Sha256::new()
        .chain_update(b"aru share-mouse v2")
        .chain_update(stretched(code))
        .chain_update(dialer_nonce)
        .chain_update(listener_nonce)
        .finalize()
        .to_vec();
    let d2l = half(&material, b"dialer->listener");
    let l2d = half(&material, b"listener->dialer");
    if i_dialed {
        (d2l, l2d)
    } else {
        (l2d, d2l)
    }
}

/// What travels between the PCs.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(tag = "t")]
pub enum Msg {
    Hello { name: String, side: String, id: String },
    /// Your turn: the pointer comes in at this fraction along your edge.
    Enter { at: f64 },
    /// Back to you, at this fraction along your edge.
    Leave { at: f64 },
    Move { dx: i32, dy: i32 },
    Button { b: u8, down: bool },
    Wheel { d: i32, h: bool },
    Key { vk: u16, scan: u16, ext: bool, down: bool },
    Clip { text: String },
    Ping,
}

fn write_frame(s: &mut TcpStream, data: &[u8]) -> std::io::Result<()> {
    let mut out = Vec::with_capacity(data.len() + 4);
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(data);
    s.write_all(&out)
}

/// Reads up to a set moment. A socket's own timeout starts over with every
/// byte, so a byte now and then would hold the line for hours.
struct Until<'a>(&'a mut TcpStream, Instant);
impl Read for Until<'_> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let left = self.1.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(std::io::ErrorKind::TimedOut.into());
        }
        self.0.set_read_timeout(Some(left))?;
        self.0.read(buf)
    }
}

/// Who is proving the code now, and who got it wrong before.
#[derive(Default)]
struct Gate(HashMap<IpAddr, Tries>);
struct Tries {
    open: usize,
    wrong: u32,
    /// Not before this.
    wait: Instant,
}

impl Gate {
    fn enter(&mut self, ip: IpAddr, now: Instant) -> bool {
        self.0.retain(|_, t| t.open > 0 || now < t.wait + Duration::from_secs(60));
        if self.0.values().map(|t| t.open).sum::<usize>() >= MAX_CHECKING {
            return false;
        }
        let t = self.0.entry(ip).or_insert(Tries { open: 0, wrong: 0, wait: now });
        if t.open >= MAX_EACH || now < t.wait {
            return false;
        }
        t.open += 1;
        true
    }

    fn leave(&mut self, ip: IpAddr, end: End, now: Instant) {
        let Some(t) = self.0.get_mut(&ip) else { return };
        t.open -= 1;
        match end {
            End::Right => t.wrong = 0,
            End::Wrong => {
                t.wrong += 1;
                t.wait = now;
                if t.wrong >= FREE_TRIES {
                    t.wait += Duration::from_secs(LONGEST_WAIT.min(1 << (t.wrong - FREE_TRIES).min(10)));
                }
            }
            End::Neither => {}
        }
    }
}

#[derive(Clone, Copy)]
enum End {
    Right,
    Wrong,
    /// Hung up, too slow, or not Aru.
    Neither,
}

/// One connection's place at the gate, given back when dropped.
struct Slot {
    gate: Arc<Mutex<Gate>>,
    ip: IpAddr,
    end: End,
}
impl Drop for Slot {
    fn drop(&mut self) {
        self.gate.lock().unwrap_or_else(|e| e.into_inner()).leave(self.ip, self.end, Instant::now());
    }
}

fn read_frame(s: &mut impl Read, max: usize) -> std::io::Result<Vec<u8>> {
    let mut len = [0u8; 4];
    s.read_exact(&mut len)?;
    let n = u32::from_be_bytes(len) as usize;
    if n > max {
        return Err(std::io::Error::other("frame too big"));
    }
    let mut buf = vec![0u8; n];
    s.read_exact(&mut buf)?;
    Ok(buf)
}

/// The connected, checked link: both PCs proved they hold the same code.
pub struct Linked {
    pub stream: TcpStream,
    pub send: Half,
    pub recv: Half,
    pub peer: Msg,
}

/// Swap hellos, derive keys, and swap encrypted Hello messages. A wrong
/// code shows up as a Hello that won't decrypt.
pub fn handshake(mut stream: TcpStream, code: &str, i_dialed: bool, me: Msg) -> Result<Linked, String> {
    let by = Instant::now() + PROVE_WITHIN;
    let _ = stream.set_nodelay(true);
    let mut mine = [0u8; 16];
    rand::thread_rng().fill(&mut mine);
    let mut hello = MAGIC.to_vec();
    hello.extend_from_slice(&mine);
    stream.write_all(&hello).map_err(|e| e.to_string())?;
    let mut theirs = [0u8; 20];
    Until(&mut stream, by).read_exact(&mut theirs).map_err(|_| NO_ANSWER.to_string())?;
    if &theirs[..4] != MAGIC && theirs.starts_with(b"ARU") {
        return Err(OTHER_VERSION.into());
    }
    if &theirs[..4] != MAGIC {
        return Err("That isn't Aru on the other end".into());
    }
    let mut their_nonce = [0u8; 16];
    their_nonce.copy_from_slice(&theirs[4..]);
    let (dn, ln) = if i_dialed { (&mine, &their_nonce) } else { (&their_nonce, &mine) };
    let (mut send, mut recv) = derive(code, dn, ln, i_dialed);
    let out = send.seal(&serde_json::to_vec(&me).map_err(|e| e.to_string())?);
    // The caller goes first. A listener that answered before checking would hand
    // anyone on the network something to try codes against.
    if i_dialed {
        write_frame(&mut stream, &out).map_err(|e| e.to_string())?;
    }
    // A listener that can't read our hello hangs up.
    let frame = read_frame(&mut Until(&mut stream, by), MAX_HELLO).map_err(|e| if i_dialed { WRONG.to_string() } else { e.to_string() })?;
    let plain = recv.open(&frame).ok_or(WRONG)?;
    let peer: Msg = serde_json::from_slice(&plain).map_err(|_| "Garbled hello")?;
    if !matches!(peer, Msg::Hello { .. }) {
        return Err("Garbled hello".into());
    }
    if !i_dialed {
        write_frame(&mut stream, &out).map_err(|e| e.to_string())?;
    }
    stream.set_read_timeout(Some(Duration::from_secs(4))).map_err(|e| e.to_string())?;
    Ok(Linked { stream, send, recv, peer })
}

// ------------------------------------------------------------ geometry

/// Bounds of all screens together.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Desk {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

/// Is the pointer on the edge that faces the other PC? Gives how far along
/// that edge (0..1).
pub fn at_edge(side: &str, px: i32, py: i32, d: &Desk) -> Option<f64> {
    let fx = ((px - d.x) as f64 / (d.w - 1).max(1) as f64).clamp(0.0, 1.0);
    let fy = ((py - d.y) as f64 / (d.h - 1).max(1) as f64).clamp(0.0, 1.0);
    match side {
        "left" if px <= d.x => Some(fy),
        "right" if px >= d.x + d.w - 1 => Some(fy),
        "above" if py <= d.y => Some(fx),
        "below" if py >= d.y + d.h - 1 => Some(fx),
        _ => None,
    }
}

/// Where the pointer goes when it comes in (or back) through `side`, `inset`
/// pixels in from the edge.
pub fn entry(side: &str, at: f64, d: &Desk, inset: i32) -> (i32, i32) {
    let at = at.clamp(0.0, 1.0);
    let along_y = d.y + (at * (d.h - 1) as f64).round() as i32;
    let along_x = d.x + (at * (d.w - 1) as f64).round() as i32;
    match side {
        "left" => (d.x + inset, along_y),
        "right" => (d.x + d.w - 1 - inset, along_y),
        "above" => (along_x, d.y + inset),
        _ => (along_x, d.y + d.h - 1 - inset),
    }
}

/// While driving this PC from the other one: does a move to (nx, ny) cross
/// back over the edge facing it? Gives how far along.
pub fn crosses_back(side: &str, nx: i32, ny: i32, d: &Desk) -> Option<f64> {
    let fx = ((nx - d.x) as f64 / (d.w - 1).max(1) as f64).clamp(0.0, 1.0);
    let fy = ((ny - d.y) as f64 / (d.h - 1).max(1) as f64).clamp(0.0, 1.0);
    match side {
        "left" if nx < d.x => Some(fy),
        "right" if nx > d.x + d.w - 1 => Some(fy),
        "above" if ny < d.y => Some(fx),
        "below" if ny > d.y + d.h - 1 => Some(fx),
        _ => None,
    }
}

pub fn opposite(side: &str) -> &'static str {
    match side {
        "left" => "right",
        "right" => "left",
        "above" => "below",
        _ => "above",
    }
}

// --------------------------------------------------------------- state

const LOCAL: u8 = 0;
const SENDING: u8 = 1;
const RECEIVING: u8 = 2;

static MODE: AtomicU8 = AtomicU8::new(LOCAL);
/// Bumped to stop the threads of an older start.
static GEN: AtomicU64 = AtomicU64::new(0);

#[derive(Serialize, Clone, Default)]
pub struct Peer {
    pub name: String,
    pub addr: String,
    #[serde(skip)]
    seen: Option<Instant>,
}

#[derive(Default)]
struct Shared {
    on: bool,
    code: String,
    side: String,
    clipboard: bool,
    peer_addr: String,
    id: String,
    tx: Option<Sender<Msg>>,
    peer_name: Option<String>,
    peer_side: Option<String>,
    error: Option<String>,
    found: Vec<Peer>,
    last_clip: u64,
    /// Which session owns the link now.
    session: u64,
}

static SHARED: Mutex<Option<Shared>> = Mutex::new(None);

fn with<T>(f: impl FnOnce(&mut Shared) -> T) -> T {
    let mut g = SHARED.lock().unwrap_or_else(|e| e.into_inner());
    f(g.get_or_insert_with(Shared::default))
}

#[derive(Serialize, Clone)]
struct Status {
    on: bool,
    code: String,
    side: String,
    name: String,
    connected: Option<String>,
    /// "local", "sending" (driving the other PC) or "receiving".
    mode: &'static str,
    error: Option<String>,
    found: Vec<Peer>,
    /// The other PC thinks it's on the same side as this one says.
    side_mismatch: bool,
    windows_only: bool,
}

fn my_name() -> String {
    std::env::var("COMPUTERNAME").or_else(|_| std::env::var("HOSTNAME")).unwrap_or_else(|_| "This PC".into())
}

fn status() -> Status {
    with(|s| {
        let fresh: Vec<Peer> = s.found.iter().filter(|p| p.seen.is_some_and(|t| t.elapsed() < Duration::from_secs(8))).cloned().collect();
        Status {
            on: s.on,
            code: s.code.clone(),
            side: s.side.clone(),
            name: my_name(),
            connected: s.peer_name.clone(),
            mode: match MODE.load(Ordering::SeqCst) {
                SENDING => "sending",
                RECEIVING => "receiving",
                _ => "local",
            },
            error: s.error.clone(),
            found: fresh,
            side_mismatch: s.peer_side.as_deref().is_some_and(|p| p != opposite(&s.side)),
            windows_only: !cfg!(windows),
        }
    })
}

fn emit_status(app: &AppHandle) {
    let _ = app.emit("share-mouse:status", status());
}

fn send(m: Msg) {
    if let Some(tx) = with(|s| s.tx.clone()) {
        let _ = tx.send(m);
    }
}

// ------------------------------------------------------------- running

fn read_settings(app: &AppHandle) {
    let g = |k: &str| wk::setting(app, &format!("tool.share-mouse.{k}"));
    with(|s| {
        s.on = g("on").as_deref() == Some("1");
        s.code = g("code").unwrap_or_default();
        s.side = g("side").filter(|v| ["left", "right", "above", "below"].contains(&v.as_str())).unwrap_or_else(|| "right".into());
        s.clipboard = g("clipboard").as_deref() != Some("0");
        s.peer_addr = g("peer").unwrap_or_default().trim().to_string();
        if s.id.is_empty() {
            s.id = format!("{:016x}", rand::thread_rng().gen::<u64>());
        }
    });
}

fn apply(app: &AppHandle) -> Result<(), String> {
    read_settings(app);
    let gen = GEN.fetch_add(1, Ordering::SeqCst) + 1;
    stop_link();
    let (on, code) = with(|s| (s.on, s.code.clone()));
    if !on {
        with(|s| s.error = None);
        emit_status(app);
        return Ok(());
    }
    if !cfg!(windows) {
        return Err("Sharing the mouse is Windows only for now".into());
    }
    if normal_code(&code).len() < 8 {
        return Err("Make a pairing code first".into());
    }
    with(|s| s.error = None);
    spawn_listener(app.clone(), gen);
    spawn_dialer(app.clone(), gen);
    spawn_finder(app.clone(), gen);
    imp::spawn_edge_watch(app.clone(), gen);
    emit_status(app);
    Ok(())
}

fn alive(gen: u64) -> bool {
    GEN.load(Ordering::SeqCst) == gen
}

fn stop_link() {
    let tx = with(|s| {
        s.peer_name = None;
        s.peer_side = None;
        s.tx.take()
    });
    drop(tx);
    imp::back_to_local();
}

fn me_hello() -> Msg {
    with(|s| Msg::Hello { name: my_name(), side: s.side.clone(), id: s.id.clone() })
}

fn spawn_listener(app: AppHandle, gen: u64) {
    let _ = std::thread::Builder::new().name("aru-share-listen".into()).spawn(move || {
        let l = match std::net::TcpListener::bind(("0.0.0.0", PORT)) {
            Ok(l) => l,
            Err(e) => {
                with(|s| s.error = Some(format!("Can't listen on port {PORT}: {e}")));
                emit_status(&app);
                return;
            }
        };
        let _ = l.set_nonblocking(true);
        let gate = Arc::new(Mutex::new(Gate::default()));
        while alive(gen) {
            match l.accept() {
                Ok((stream, from)) => {
                    // More at once than anyone pairing needs, or guessing: hang up.
                    if with(|s| s.tx.is_some()) || !gate.lock().unwrap_or_else(|e| e.into_inner()).enter(from.ip(), Instant::now()) {
                        continue;
                    }
                    let slot = Slot { gate: gate.clone(), ip: from.ip(), end: End::Neither };
                    let _ = stream.set_nonblocking(false);
                    let app = app.clone();
                    std::thread::spawn(move || run_session(app, gen, stream, false, Some(slot)));
                }
                Err(_) => std::thread::sleep(Duration::from_millis(200)),
            }
        }
    });
}

/// Add this tool's port to a peer address unless it already names one. A bare
/// IPv6 literal needs brackets before a port can follow it.
fn with_port(addr: &str) -> String {
    let addr = addr.trim();
    if addr.parse::<SocketAddr>().is_ok() {
        return addr.to_string();
    }
    let bare = addr.strip_prefix('[').and_then(|s| s.strip_suffix(']')).unwrap_or(addr);
    if let Ok(ip) = bare.parse::<IpAddr>() {
        return match ip {
            IpAddr::V4(ip) => format!("{ip}:{PORT}"),
            IpAddr::V6(ip) => format!("[{ip}]:{PORT}"),
        };
    }
    if addr.contains(':') {
        // host:port, or a scoped IPv6 literal we cannot bracket safely.
        addr.to_string()
    } else {
        format!("{addr}:{PORT}")
    }
}

fn spawn_dialer(app: AppHandle, gen: u64) {
    let _ = std::thread::Builder::new().name("aru-share-dial".into()).spawn(move || {
        while alive(gen) {
            let (connected, addr) = with(|s| (s.tx.is_some(), s.peer_addr.clone()));
            if !connected && !addr.is_empty() {
                let target = with_port(&addr);
                let resolved = std::net::ToSocketAddrs::to_socket_addrs(&target).ok().and_then(|mut a| a.next());
                if let Some(sa) = resolved {
                    if let Ok(stream) = TcpStream::connect_timeout(&sa, Duration::from_secs(2)) {
                        run_session(app.clone(), gen, stream, true, None);
                    }
                }
            }
            for _ in 0..15 {
                if !alive(gen) {
                    return;
                }
                std::thread::sleep(Duration::from_millis(200));
            }
        }
    });
}

/// Announce this PC and list others on the network (names and addresses
/// only; the code never leaves the PC).
fn spawn_finder(app: AppHandle, gen: u64) {
    let _ = std::thread::Builder::new().name("aru-share-find".into()).spawn(move || {
        let Ok(sock) = UdpSocket::bind(("0.0.0.0", FIND_PORT)) else { return };
        let _ = sock.set_broadcast(true);
        let _ = sock.set_read_timeout(Some(Duration::from_millis(500)));
        let mut last_sent = Instant::now() - Duration::from_secs(10);
        let mut buf = [0u8; 512];
        while alive(gen) {
            if last_sent.elapsed() > Duration::from_secs(2) {
                let id = with(|s| s.id.clone());
                let msg = format!("ARU-SHARE1|{id}|{}", my_name());
                let _ = sock.send_to(msg.as_bytes(), ("255.255.255.255", FIND_PORT));
                last_sent = Instant::now();
            }
            if let Ok((n, from)) = sock.recv_from(&mut buf) {
                let text = String::from_utf8_lossy(&buf[..n]).to_string();
                let mut parts = text.splitn(3, '|');
                if parts.next() != Some("ARU-SHARE1") {
                    continue;
                }
                let (Some(id), Some(name)) = (parts.next(), parts.next()) else { continue };
                let mine = with(|s| s.id.clone());
                if id == mine {
                    continue;
                }
                let addr = from.ip().to_string();
                let changed = with(|s| {
                    let fresh = !s.found.iter().any(|p| p.addr == addr && p.seen.is_some_and(|t| t.elapsed() < Duration::from_secs(8)));
                    s.found.retain(|p| p.addr != addr && p.seen.is_some_and(|t| t.elapsed() < Duration::from_secs(8)));
                    if s.found.len() >= MAX_FOUND {
                        return false;
                    }
                    s.found.push(Peer { name: name.chars().take(60).collect(), addr, seen: Some(Instant::now()) });
                    fresh
                });
                if changed {
                    emit_status(&app);
                }
            }
        }
    });
}

/// Whether a failed connection is worth telling the user. Anyone on the
/// network can knock here, so of those only what the user can put right.
fn worth_saying(error: &str, dialed: bool, shown: Option<&str>) -> bool {
    if dialed {
        // Hung up on for trying a wrong code too often: the code is the news.
        !(error == NO_ANSWER && shown == Some(WRONG))
    } else {
        error == WRONG || error == OTHER_VERSION
    }
}

/// `slot` is a caller's place at the gate until it has proved the code.
fn run_session(app: AppHandle, gen: u64, stream: TcpStream, dialed: bool, mut slot: Option<Slot>) {
    if with(|s| s.tx.is_some()) {
        return;
    }
    let code = with(|s| s.code.clone());
    let linked = match handshake(stream, &code, dialed, me_hello()) {
        Ok(l) => l,
        Err(e) => {
            if let Some(slot) = slot.as_mut().filter(|_| e == WRONG) {
                slot.end = End::Wrong;
            }
            with(|s| {
                if s.tx.is_none() && worth_saying(&e, dialed, s.error.as_deref()) {
                    s.error = Some(e);
                }
            });
            emit_status(&app);
            return;
        }
    };
    if let Some(slot) = slot.as_mut() {
        slot.end = End::Right;
    }
    drop(slot);
    let Linked { stream, mut send, mut recv, peer } = linked;
    let Msg::Hello { name, side, .. } = peer else { return };
    let Ok(mut writer) = stream.try_clone() else { return };
    let (tx, rx) = channel::<Msg>();
    static SESSIONS: AtomicU64 = AtomicU64::new(0);
    let session = SESSIONS.fetch_add(1, Ordering::SeqCst) + 1;
    let won = with(|s| {
        if s.tx.is_some() {
            return false;
        }
        s.tx = Some(tx);
        s.session = session;
        s.peer_name = Some(name.chars().take(60).collect());
        s.peer_side = Some(side);
        s.error = None;
        true
    });
    if !won {
        return;
    }
    emit_status(&app);
    // Writer: everything for the other PC goes through here, plus a ping
    // every second so both sides notice a dead link quickly.
    let wgen = gen;
    std::thread::spawn(move || loop {
        match rx.recv_timeout(Duration::from_secs(1)) {
            Ok(m) => {
                let Ok(plain) = serde_json::to_vec(&m) else { continue };
                if write_frame(&mut writer, &send.seal(&plain)).is_err() {
                    break;
                }
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                if !alive(wgen) || write_frame(&mut writer, &send.seal(br#"{"t":"Ping"}"#)).is_err() {
                    break;
                }
            }
            Err(_) => break,
        }
    });
    let mut reader = stream;
    loop {
        if !alive(gen) {
            break;
        }
        let Ok(frame) = read_frame(&mut reader, MAX_FRAME) else { break };
        let Some(plain) = recv.open(&frame) else { break };
        let Ok(m) = serde_json::from_slice::<Msg>(&plain) else { continue };
        imp::handle(&app, m);
    }
    let _ = reader.shutdown(std::net::Shutdown::Both);
    let mine = with(|s| s.tx.is_some() && s.session == session);
    if mine {
        stop_link();
        with(|s| s.error = Some("Lost the link to the other computer".into()));
    }
    emit_status(&app);
}

fn clip_hash(t: &str) -> u64 {
    let d = Sha256::digest(t.as_bytes());
    u64::from_le_bytes([d[0], d[1], d[2], d[3], d[4], d[5], d[6], d[7]])
}

/// Send our copied text across if it changed since the last hand-over.
fn share_clipboard() {
    if !with(|s| s.clipboard) {
        return;
    }
    let Some(text) = clip_read() else { return };
    if text.is_empty() || text.len() > 512 * 1024 {
        return;
    }
    let h = clip_hash(&text);
    if with(|s| std::mem::replace(&mut s.last_clip, h)) != h {
        send(Msg::Clip { text });
    }
}

fn take_clipboard(text: &str) {
    if !with(|s| s.clipboard) {
        return;
    }
    with(|s| s.last_clip = clip_hash(text));
    clip_write(text);
}

#[cfg(any(windows, target_os = "macos", target_os = "linux"))]
fn clip_read() -> Option<String> {
    crate::system::clipboard::native::read_text()
}
#[cfg(any(windows, target_os = "macos", target_os = "linux"))]
fn clip_write(text: &str) {
    let _ = crate::system::clipboard::native::write_text(text);
}
#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
fn clip_read() -> Option<String> {
    None
}
#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
fn clip_write(_text: &str) {}

pub fn call(app: &AppHandle, action: &str, _args: Value) -> Result<Value, String> {
    match action {
        "status" => wk::json(status()),
        "apply" => {
            apply(app)?;
            wk::json(status())
        }
        "new_code" => Ok(Value::String(new_code())),
        "take_back" => {
            imp::take_back();
            wk::json(status())
        }
        _ => Err(super::unknown("share-mouse", action)),
    }
}

pub fn start(app: &AppHandle) {
    read_settings(app);
    if with(|s| s.on) {
        if let Err(e) = apply(app) {
            crate::life::log(&format!("share mouse: {e}"));
        }
    }
}

// ------------------------------------------------------- Windows input

#[cfg(windows)]
mod imp {
    use super::*;
    use crate::tools::wk::pump::Pump;
    use std::collections::BTreeMap;
    use windows::Win32::Foundation::{LPARAM, LRESULT, POINT, WPARAM};
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT, KEYBD_EVENT_FLAGS, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP,
        MOUSEEVENTF_ABSOLUTE, MOUSEEVENTF_HWHEEL, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP,
        MOUSEEVENTF_MOVE, MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, MOUSEEVENTF_VIRTUALDESK, MOUSEEVENTF_WHEEL, MOUSEEVENTF_XDOWN, MOUSEEVENTF_XUP,
        MOUSEINPUT, MOUSE_EVENT_FLAGS, VIRTUAL_KEY,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        CallNextHookEx, GetCursorPos, GetSystemMetrics, SetCursorPos, SetWindowsHookExW, UnhookWindowsHookEx,
        KBDLLHOOKSTRUCT, LLKHF_EXTENDED, LLKHF_INJECTED, LLMHF_INJECTED, MSLLHOOKSTRUCT, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN,
        SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, WH_KEYBOARD_LL, WH_MOUSE_LL, WM_KEYDOWN, WM_KEYUP, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MBUTTONDOWN,
        WM_MBUTTONUP, WM_MOUSEHWHEEL, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_RBUTTONDOWN, WM_RBUTTONUP, WM_SYSKEYDOWN, WM_SYSKEYUP,
        WM_XBUTTONDOWN, WM_XBUTTONUP,
    };

    /// Marks Aru's own injected input so the hooks pass it through.
    const MARK: usize = 0x4152_534D; // "ARSM"

    static HOOKS: Pump = Pump::new("aru-share-hooks");
    static PARK: Mutex<(i32, i32)> = Mutex::new((0, 0));
    static LAST_SEEN: Mutex<Option<Instant>> = Mutex::new(None);
    /// Keys and buttons pressed on this PC by the other one: (is a button,
    /// code) to the key's (scan code, extended), needed to let it go again.
    static PRESSED: Mutex<BTreeMap<(bool, u16), (u16, bool)>> = Mutex::new(BTreeMap::new());

    fn desk() -> Desk {
        unsafe {
            Desk {
                x: GetSystemMetrics(SM_XVIRTUALSCREEN),
                y: GetSystemMetrics(SM_YVIRTUALSCREEN),
                w: GetSystemMetrics(SM_CXVIRTUALSCREEN).max(1),
                h: GetSystemMetrics(SM_CYVIRTUALSCREEN).max(1),
            }
        }
    }

    fn cursor() -> (i32, i32) {
        let mut p = POINT::default();
        unsafe {
            let _ = GetCursorPos(&mut p);
        }
        (p.x, p.y)
    }

    fn held(vk: u16) -> bool {
        unsafe { (GetAsyncKeyState(vk as i32) as u16 & 0x8000) != 0 }
    }

    fn side() -> String {
        with(|s| s.side.clone())
    }

    // ------------------------------------------- driving the other PC

    unsafe extern "system" fn mouse_proc(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
        if code >= 0 && MODE.load(Ordering::SeqCst) == SENDING {
            let m = &*(l.0 as *const MSLLHOOKSTRUCT);
            if m.flags & LLMHF_INJECTED == 0 {
                let hi = (m.mouseData >> 16) as u16;
                let msg = match w.0 as u32 {
                    WM_MOUSEMOVE => {
                        let (px, py) = *PARK.lock().unwrap_or_else(|e| e.into_inner());
                        let (dx, dy) = (m.pt.x - px, m.pt.y - py);
                        (dx != 0 || dy != 0).then_some(Msg::Move { dx, dy })
                    }
                    WM_LBUTTONDOWN => Some(Msg::Button { b: 1, down: true }),
                    WM_LBUTTONUP => Some(Msg::Button { b: 1, down: false }),
                    WM_RBUTTONDOWN => Some(Msg::Button { b: 2, down: true }),
                    WM_RBUTTONUP => Some(Msg::Button { b: 2, down: false }),
                    WM_MBUTTONDOWN => Some(Msg::Button { b: 3, down: true }),
                    WM_MBUTTONUP => Some(Msg::Button { b: 3, down: false }),
                    WM_XBUTTONDOWN => Some(Msg::Button { b: if hi == 1 { 4 } else { 5 }, down: true }),
                    WM_XBUTTONUP => Some(Msg::Button { b: if hi == 1 { 4 } else { 5 }, down: false }),
                    WM_MOUSEWHEEL => Some(Msg::Wheel { d: hi as i16 as i32, h: false }),
                    WM_MOUSEHWHEEL => Some(Msg::Wheel { d: hi as i16 as i32, h: true }),
                    _ => None,
                };
                if let Some(msg) = msg {
                    send(msg);
                }
                return LRESULT(1);
            }
        }
        CallNextHookEx(None, code, w, l)
    }

    unsafe extern "system" fn key_proc(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
        if code >= 0 && MODE.load(Ordering::SeqCst) == SENDING {
            let k = &*(l.0 as *const KBDLLHOOKSTRUCT);
            if k.flags.0 & LLKHF_INJECTED.0 == 0 || k.dwExtraInfo != MARK {
                let down = matches!(w.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
                let up = matches!(w.0 as u32, WM_KEYUP | WM_SYSKEYUP);
                // Ctrl+Alt+Home: take the mouse back, whatever the other PC does.
                if down && k.vkCode == 0x24 && held(0x11) && held(0x12) {
                    std::thread::spawn(take_back);
                    return LRESULT(1);
                }
                if down || up {
                    send(Msg::Key { vk: k.vkCode as u16, scan: k.scanCode as u16, ext: k.flags.0 & LLKHF_EXTENDED.0 != 0, down });
                }
                return LRESULT(1);
            }
        }
        CallNextHookEx(None, code, w, l)
    }

    fn hooks_on() {
        HOOKS.start(
            // SAFETY: the hooks are set and removed on the pump's thread, with static callbacks.
            || unsafe { Some((SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_proc), None, 0), SetWindowsHookExW(WH_KEYBOARD_LL, Some(key_proc), None, 0))) },
            |_| false,
            |(m, k)| {
                for hook in [m, k].into_iter().flatten() {
                    let _ = unsafe { UnhookWindowsHookEx(hook) };
                }
            },
        );
    }

    fn start_sending(at: f64, park: (i32, i32)) {
        share_clipboard();
        *PARK.lock().unwrap_or_else(|e| e.into_inner()) = park;
        *LAST_SEEN.lock().unwrap_or_else(|e| e.into_inner()) = Some(Instant::now());
        MODE.store(SENDING, Ordering::SeqCst);
        hooks_on();
        send(Msg::Enter { at });
    }

    /// Stop driving the other PC (or being driven) and give this PC its
    /// own mouse and keyboard back.
    pub fn back_to_local() {
        let was = MODE.swap(LOCAL, Ordering::SeqCst);
        HOOKS.stop();
        if was == RECEIVING {
            release_all();
        }
    }

    pub fn take_back() {
        let mode = MODE.load(Ordering::SeqCst);
        if mode == SENDING {
            send(Msg::Leave { at: 0.5 });
            back_to_local();
            let d = desk();
            let (x, y) = entry(&side(), 0.5, &d, 60);
            unsafe {
                let _ = SetCursorPos(x, y);
            }
        } else if mode == RECEIVING {
            back_to_local();
        }
    }

    /// Watch for the pointer on the edge facing the other PC, and for a
    /// silent link while driving it.
    pub fn spawn_edge_watch(app: AppHandle, gen: u64) {
        let _ = std::thread::Builder::new().name("aru-share-edge".into()).spawn(move || {
            let mut armed = true;
            while alive(gen) {
                std::thread::sleep(Duration::from_millis(8));
                let connected = with(|s| s.tx.is_some());
                let mode = MODE.load(Ordering::SeqCst);
                if mode == SENDING {
                    let quiet = LAST_SEEN.lock().unwrap_or_else(|e| e.into_inner()).is_some_and(|t| t.elapsed() > Duration::from_secs(3));
                    if !connected || quiet {
                        back_to_local();
                        emit_status(&app);
                    }
                    continue;
                }
                if !connected || mode != LOCAL {
                    continue;
                }
                let (x, y) = cursor();
                let d = desk();
                let s = side();
                match at_edge(&s, x, y, &d) {
                    // Not while dragging something, and only after the
                    // pointer has been away from the edge since last time.
                    Some(at) if armed && !held(0x01) && !held(0x02) => {
                        armed = false;
                        start_sending(at, (x, y));
                        emit_status(&app);
                    }
                    Some(_) => {}
                    None => armed = true,
                }
            }
            back_to_local();
        });
    }

    // ------------------------------------------- being driven

    fn mouse(flags: MOUSE_EVENT_FLAGS, dx: i32, dy: i32, data: i32) -> INPUT {
        INPUT {
            r#type: INPUT_MOUSE,
            Anonymous: INPUT_0 { mi: MOUSEINPUT { dx, dy, mouseData: data as u32, dwFlags: flags, time: 0, dwExtraInfo: MARK } },
        }
    }

    fn inject(i: INPUT) {
        unsafe { SendInput(&[i], std::mem::size_of::<INPUT>() as i32) };
    }

    fn move_to(x: i32, y: i32) {
        let d = desk();
        let nx = ((x - d.x) as i64 * 65535 / (d.w - 1).max(1) as i64) as i32;
        let ny = ((y - d.y) as i64 * 65535 / (d.h - 1).max(1) as i64) as i32;
        inject(mouse(MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK, nx, ny, 0));
    }

    fn pressed(on: bool, key: (bool, u16), how: (u16, bool)) {
        let mut g = PRESSED.lock().unwrap_or_else(|e| e.into_inner());
        if on {
            g.insert(key, how);
        } else {
            g.remove(&key);
        }
    }

    fn button(b: u8, down: bool) {
        let (flags, data) = match (b, down) {
            (1, true) => (MOUSEEVENTF_LEFTDOWN, 0),
            (1, false) => (MOUSEEVENTF_LEFTUP, 0),
            (2, true) => (MOUSEEVENTF_RIGHTDOWN, 0),
            (2, false) => (MOUSEEVENTF_RIGHTUP, 0),
            (3, true) => (MOUSEEVENTF_MIDDLEDOWN, 0),
            (3, false) => (MOUSEEVENTF_MIDDLEUP, 0),
            (4 | 5, true) => (MOUSEEVENTF_XDOWN, if b == 4 { 1 } else { 2 }),
            (4 | 5, false) => (MOUSEEVENTF_XUP, if b == 4 { 1 } else { 2 }),
            _ => return,
        };
        pressed(down, (true, b as u16), (0, false));
        inject(mouse(flags, 0, 0, data));
    }

    fn key(vk: u16, scan: u16, ext: bool, down: bool) {
        let mut flags = if down { KEYBD_EVENT_FLAGS(0) } else { KEYEVENTF_KEYUP };
        if ext {
            flags |= KEYEVENTF_EXTENDEDKEY;
        }
        pressed(down, (false, vk), (scan, ext));
        inject(INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VIRTUAL_KEY(vk), wScan: scan, dwFlags: flags, time: 0, dwExtraInfo: MARK } },
        });
    }

    /// Let go of anything the other PC was holding down here.
    fn release_all() {
        let held = std::mem::take(&mut *PRESSED.lock().unwrap_or_else(|e| e.into_inner()));
        for ((is_button, code), (scan, ext)) in held {
            if is_button {
                button(code as u8, false);
            } else {
                key(code, scan, ext, false);
            }
        }
    }

    pub fn handle(app: &AppHandle, m: Msg) {
        *LAST_SEEN.lock().unwrap_or_else(|e| e.into_inner()) = Some(Instant::now());
        match m {
            Msg::Enter { at } => {
                if MODE.load(Ordering::SeqCst) == SENDING {
                    // Both pushed at once: the newest push wins.
                    back_to_local();
                }
                MODE.store(RECEIVING, Ordering::SeqCst);
                let (x, y) = entry(&side(), at, &desk(), 2);
                move_to(x, y);
                emit_status(app);
            }
            Msg::Leave { at } => {
                if MODE.load(Ordering::SeqCst) == SENDING {
                    back_to_local();
                    let (x, y) = entry(&side(), at, &desk(), 40);
                    unsafe {
                        let _ = SetCursorPos(x, y);
                    }
                } else {
                    back_to_local();
                }
                emit_status(app);
            }
            Msg::Move { dx, dy } if MODE.load(Ordering::SeqCst) == RECEIVING => {
                let (x, y) = cursor();
                let (nx, ny) = (x.saturating_add(dx), y.saturating_add(dy));
                let d = desk();
                if let Some(at) = crosses_back(&side(), nx, ny, &d) {
                    if !held(0x01) {
                        share_clipboard();
                        send(Msg::Leave { at });
                        back_to_local();
                        emit_status(app);
                        return;
                    }
                }
                move_to(nx.clamp(d.x, d.x + d.w - 1), ny.clamp(d.y, d.y + d.h - 1));
            }
            Msg::Button { b, down } if MODE.load(Ordering::SeqCst) == RECEIVING => button(b, down),
            Msg::Wheel { d, h } if MODE.load(Ordering::SeqCst) == RECEIVING => {
                inject(mouse(if h { MOUSEEVENTF_HWHEEL } else { MOUSEEVENTF_WHEEL }, 0, 0, d));
            }
            Msg::Key { vk, scan, ext, down } if MODE.load(Ordering::SeqCst) == RECEIVING => key(vk, scan, ext, down),
            Msg::Clip { text } => take_clipboard(&text),
            _ => {}
        }
    }
}

#[cfg(not(windows))]
mod imp {
    use super::*;
    pub fn back_to_local() {
        MODE.store(LOCAL, Ordering::SeqCst);
    }
    pub fn take_back() {
        back_to_local();
    }
    pub fn spawn_edge_watch(_app: AppHandle, _gen: u64) {}
    pub fn handle(_app: &AppHandle, m: Msg) {
        if let Msg::Clip { text } = m {
            take_clipboard(&text);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn peer_addresses_get_one_port() {
        assert_eq!(with_port("::1"), format!("[::1]:{PORT}"));
        assert_eq!(with_port("[::1]"), format!("[::1]:{PORT}"));
        assert_eq!(with_port("[::1]:5000"), "[::1]:5000");
        assert_eq!(with_port("192.0.2.1"), format!("192.0.2.1:{PORT}"));
        assert_eq!(with_port("192.0.2.1:5000"), "192.0.2.1:5000");
        assert_eq!(with_port("peer.local"), format!("peer.local:{PORT}"));
        assert_eq!(with_port("peer.local:5000"), "peer.local:5000");
        assert_eq!(with_port("fe80::1"), format!("[fe80::1]:{PORT}"));
    }

    #[test]
    fn codes() {
        let c = new_code();
        assert_eq!(c.len(), 9);
        assert_eq!(normal_code(&c).len(), 8);
        assert_eq!(normal_code(" abcd-efgh "), "ABCDEFGH");
        assert!(!c.contains('0') && !c.contains('O') && !c.contains('1') && !c.contains('I'));
    }

    #[test]
    fn guessing_codes_is_slow() {
        let ip = |n: u8| IpAddr::from([192, 168, 1, n]);
        let (mut g, t) = (Gate::default(), Instant::now());
        let after = |ms: u64| t + Duration::from_millis(ms);
        // One computer can't take every place; the others still get in.
        assert!(g.enter(ip(1), t) && g.enter(ip(1), t) && !g.enter(ip(1), t));
        assert!(g.enter(ip(2), t) && g.enter(ip(2), t) && !g.enter(ip(3), t));
        for n in [1, 1, 2, 2] {
            g.leave(ip(n), End::Neither, t);
        }
        for _ in 0..FREE_TRIES {
            assert!(g.enter(ip(1), t));
            g.leave(ip(1), End::Wrong, t);
        }
        assert!(!g.enter(ip(1), after(900)) && g.enter(ip(2), after(900)));
        assert!(g.enter(ip(1), after(1100)));
        g.leave(ip(1), End::Wrong, after(1100));
        assert!(!g.enter(ip(1), after(3000)) && g.enter(ip(1), after(3200)));
        // The right code clears it.
        g.leave(ip(1), End::Right, after(3200));
        assert!(g.enter(ip(1), after(3200)));
    }

    #[test]
    fn a_trickle_of_bytes_doesnt_hold_the_line() {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let mut slow = TcpStream::connect(l.local_addr().unwrap()).unwrap();
        let (mut s, _) = l.accept().unwrap();
        std::thread::spawn(move || while slow.write_all(b"A").is_ok() {
            std::thread::sleep(Duration::from_millis(50));
        });
        let start = Instant::now();
        let got = Until(&mut s, start + Duration::from_millis(300)).read_exact(&mut [0u8; 4096]);
        assert!(got.is_err() && start.elapsed() < Duration::from_secs(3));
    }

    #[test]
    fn strangers_cant_write_on_the_panel() {
        assert!(!worth_saying(NO_ANSWER, false, None) && !worth_saying("Garbled hello", false, None));
        assert!(worth_saying(WRONG, false, None) && worth_saying(NO_ANSWER, true, None));
        assert!(!worth_saying(NO_ANSWER, true, Some(WRONG)));
    }

    #[test]
    fn both_sides_get_matching_keys() {
        let (dn, ln) = ([1u8; 16], [2u8; 16]);
        let (mut a_send, mut a_recv) = derive("ABCD-EFGH", &dn, &ln, true);
        let (mut b_send, mut b_recv) = derive("abcdefgh", &dn, &ln, false);
        let sealed = a_send.seal(b"hello");
        assert_ne!(&sealed[..5], b"hello");
        assert_eq!(b_recv.open(&sealed).as_deref(), Some(&b"hello"[..]));
        let back = b_send.seal(b"hi");
        assert_eq!(a_recv.open(&back).as_deref(), Some(&b"hi"[..]));
        // Replaying an old message fails: the counter moved on.
        assert!(b_recv.open(&sealed).is_none());
        // Another code can't read it.
        let (mut x_send, _) = derive("ZZZZ-ZZZZ", &dn, &ln, true);
        let (_, mut y_recv) = derive("ABCD-EFGH", &dn, &ln, false);
        assert!(y_recv.open(&x_send.seal(b"nope")).is_none());
    }

    #[test]
    fn messages_round_trip() {
        for m in [Msg::Move { dx: -3, dy: 7 }, Msg::Key { vk: 0x41, scan: 30, ext: false, down: true }, Msg::Enter { at: 0.25 }, Msg::Ping] {
            let j = serde_json::to_vec(&m).unwrap();
            assert_eq!(serde_json::from_slice::<Msg>(&j).unwrap(), m);
        }
    }

    #[test]
    fn edges() {
        let d = Desk { x: -1920, y: 0, w: 3840, h: 1080 };
        assert_eq!(at_edge("right", 1919, 539, &d).map(|f| (f * 100.0).round()), Some(50.0));
        assert_eq!(at_edge("right", 1900, 539, &d), None);
        assert_eq!(at_edge("left", -1920, 0, &d), Some(0.0));
        assert_eq!(at_edge("above", 0, 0, &d).map(|f| (f * 2.0).round()), Some(1.0));
        assert_eq!(entry("left", 0.5, &d, 2), (-1918, 540));
        assert_eq!(entry("right", 1.0, &d, 40), (1879, 1079));
        assert!(crosses_back("left", -1925, 100, &d).is_some());
        assert_eq!(crosses_back("left", -1900, 100, &d), None);
        assert!(crosses_back("below", 0, 1080, &d).is_some());
        assert_eq!(opposite("left"), "right");
        assert_eq!(opposite("below"), "above");
    }

    #[test]
    fn handshake_over_loopback() {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = l.local_addr().unwrap();
        let server = std::thread::spawn(move || {
            let (s, _) = l.accept().unwrap();
            handshake(s, "ABCD-EFGH", false, Msg::Hello { name: "B".into(), side: "left".into(), id: "b".into() })
        });
        let c = TcpStream::connect(addr).unwrap();
        let mut a = handshake(c, "abcd efgh", true, Msg::Hello { name: "A".into(), side: "right".into(), id: "a".into() }).unwrap();
        let mut b = server.join().unwrap().unwrap();
        assert!(matches!(&a.peer, Msg::Hello { name, .. } if name == "B"));
        assert!(matches!(&b.peer, Msg::Hello { name, .. } if name == "A"));
        // Messages flow both ways after the handshake.
        let m = serde_json::to_vec(&Msg::Move { dx: 5, dy: -2 }).unwrap();
        write_frame(&mut a.stream, &a.send.seal(&m)).unwrap();
        let got = b.recv.open(&read_frame(&mut b.stream, MAX_FRAME).unwrap()).unwrap();
        assert_eq!(serde_json::from_slice::<Msg>(&got).unwrap(), Msg::Move { dx: 5, dy: -2 });
    }

    #[test]
    fn wrong_code_is_refused() {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = l.local_addr().unwrap();
        let server = std::thread::spawn(move || {
            let (s, _) = l.accept().unwrap();
            handshake(s, "AAAA-AAAA", false, Msg::Hello { name: "B".into(), side: "left".into(), id: "b".into() }).err()
        });
        let c = TcpStream::connect(addr).unwrap();
        let err = handshake(c, "BBBB-BBBB", true, Msg::Hello { name: "A".into(), side: "right".into(), id: "a".into() }).err();
        assert!(err.unwrap().contains("don't match"));
        assert!(server.join().unwrap().is_some());
    }

    #[test]
    fn a_listener_says_nothing_until_the_caller_proves_the_code() {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = l.local_addr().unwrap();
        let server = std::thread::spawn(move || {
            let (s, _) = l.accept().unwrap();
            handshake(s, "AAAA-AAAA", false, Msg::Hello { name: "B".into(), side: "left".into(), id: "b".into() }).err()
        });
        let mut c = TcpStream::connect(addr).unwrap();
        c.write_all(&[&MAGIC[..], &[7; 16]].concat()).unwrap();
        write_frame(&mut c, &[0; 64]).unwrap();
        let mut got = Vec::new();
        let _ = c.read_to_end(&mut got);
        // Only its version and random number, nothing sealed with the code.
        assert_eq!(got.len(), 20);
        assert!(server.join().unwrap().is_some());
    }
}
