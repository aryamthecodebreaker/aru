//! How a hook or plugin of Aru's and the running Aru know each other.
//!
//! Both can read the same secret in Aru's data folder, and neither ever sends
//! it. On each connection the hook says hello with a random word, Aru answers
//! with one of its own and a proof that it knows the secret, and only then
//! does the hook send its event, with a proof in return. A proof counts for
//! one connection only. When Aru's doesn't fit, the hook does as it does when
//! Aru isn't running: nothing, and the agent asks in its own window.
//! `opencode_plugin.js` does the same as `greet`.

use std::collections::HashMap;
use std::io::Write;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpStream};
use std::time::{Duration, Instant};

use rand::Rng;
use ring::hmac;

use crate::agents::{read_reply, read_request, Until};

pub const HELLO: &str = "/hello";
/// How long Aru may take to answer a hello. It does so at once.
const HELLO_WAIT: Duration = Duration::from_secs(5);
/// How long the other end may take to send its event after that. Longer: on a
/// busy computer OpenCode or Kilo can be slow to read the answer.
const EVENT_WAIT: Duration = Duration::from_secs(15);

/// `side` is who proves it: "aru" or "hook". `port` is the hook's end of the line.
fn told(side: &str, port: u16, hook: &str, aru: &str) -> String {
    format!("{side} {port} {hook} {aru}")
}

fn proof(secret: &str, side: &str, port: u16, hook: &str, aru: &str) -> String {
    let key = hmac::Key::new(hmac::HMAC_SHA256, secret.as_bytes());
    hmac::sign(&key, told(side, port, hook, aru).as_bytes()).as_ref().iter().map(|b| format!("{b:02x}")).collect()
}

fn proves(got: Option<&String>, secret: &str, side: &str, port: u16, hook: &str, aru: &str) -> bool {
    let bytes: Option<Vec<u8>> = got.filter(|p| p.len() == 64 && p.is_ascii()).and_then(|p| (0..64).step_by(2).map(|i| u8::from_str_radix(&p[i..i + 2], 16).ok()).collect());
    let key = hmac::Key::new(hmac::HMAC_SHA256, secret.as_bytes());
    bytes.is_some_and(|b| hmac::verify(&key, told(side, port, hook, aru).as_bytes(), &b).is_ok())
}

fn word() -> String {
    rand::thread_rng().sample_iter(&rand::distributions::Alphanumeric).take(32).map(char::from).collect()
}

fn a_word(w: &str) -> bool {
    (16..=128).contains(&w.len()) && w.chars().all(|c| c.is_ascii_alphanumeric())
}

/// The hook's side: make sure it's this user's Aru that listens. Gives the
/// proof to send with the event, or None when it isn't.
pub fn greet(mut stream: &TcpStream, secret: &str) -> Option<String> {
    let port = stream.local_addr().ok()?.port();
    let mine = word();
    stream.set_read_timeout(Some(HELLO_WAIT)).ok()?;
    stream.write_all(format!("GET {HELLO} HTTP/1.1\r\nHost: 127.0.0.1\r\nX-Aru-Nonce: {mine}\r\n\r\n").as_bytes()).ok()?;
    let (headers, _) = read_reply(&mut stream)?;
    let theirs = headers.get("x-aru-nonce").filter(|w| a_word(w))?;
    proves(headers.get("x-aru-proof"), secret, "aru", port, &mine, theirs).then(|| proof(secret, "hook", port, &mine, theirs))
}

/// What a hook sends: the path, the headers and the body.
pub type Request = (String, HashMap<String, String>, Vec<u8>);

/// Aru's side, after a hello: prove it's Aru, then read the event. None when
/// what comes next isn't from a hook of this user's.
pub fn welcome(stream: &mut TcpStream, secret: &str, hello: &HashMap<String, String>) -> Option<Request> {
    let port = match stream.peer_addr().ok()? {
        SocketAddr::V4(a) if IpAddr::V4(*a.ip()) == IpAddr::V4(Ipv4Addr::LOCALHOST) => a.port(),
        _ => return None,
    };
    let theirs = hello.get("x-aru-nonce").filter(|w| a_word(w))?;
    let mine = word();
    let proof = proof(secret, "aru", port, theirs, &mine);
    write!(stream, "HTTP/1.1 200 OK\r\nX-Aru-Nonce: {mine}\r\nX-Aru-Proof: {proof}\r\nContent-Length: 0\r\n\r\n").ok()?;
    let request = read_request(&mut Until(stream, Instant::now() + EVENT_WAIT))?;
    proves(request.1.get("x-aru-proof"), secret, "hook", port, theirs, &mine).then_some(request)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;
    use std::net::TcpListener;

    const SECRET: &str = "0123456789abcdef0123456789abcdef";

    fn pair() -> (TcpStream, TcpStream) {
        let l = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let hook = TcpStream::connect(l.local_addr().unwrap()).unwrap();
        (l.accept().unwrap().0, hook)
    }

    /// What Aru reads after a hello, when the hook has `secret`.
    fn meet(secret: &'static str) -> (Option<Request>, bool) {
        let (mut aru, hook) = pair();
        let t = std::thread::spawn(move || {
            let proof = greet(&hook, secret);
            let known = proof.is_some();
            let _ = (&hook).write_all(format!("POST /claude HTTP/1.1\r\nX-Aru-Proof: {}\r\nContent-Length: 2\r\n\r\n{{}}", proof.unwrap_or_default()).as_bytes());
            known
        });
        let (path, hello, _) = read_request(&mut aru).unwrap();
        assert_eq!(path, HELLO);
        assert!(!format!("{hello:?}").contains(secret));
        (welcome(&mut aru, SECRET, &hello), t.join().unwrap())
    }

    #[test]
    fn a_hook_and_aru_know_each_other() {
        let (request, known) = meet(SECRET);
        let (path, _, body) = request.unwrap();
        assert!(known && path == "/claude" && body == b"{}");
        // With another secret, neither believes the other.
        let (request, known) = meet("another-secret-another-secret-00");
        assert!(request.is_none() && !known);
    }

    #[test]
    fn a_hook_tells_nothing_to_anyone_else() {
        // Aru's true answers, but to another hello or for another line.
        let answers: [fn(u16, &str) -> String; 5] = [
            |_, _| "HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n".into(),
            |_, _| "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n".into(),
            |port, _| answer(&proof(SECRET, "aru", port, &"b".repeat(32), &"a".repeat(32))),
            |port, hook| answer(&proof(SECRET, "aru", port ^ 1, hook, &"a".repeat(32))),
            |port, hook| answer(&proof(SECRET, "hook", port, hook, &"a".repeat(32))),
        ];
        fn answer(proof: &str) -> String {
            format!("HTTP/1.1 200 OK\r\nX-Aru-Nonce: {}\r\nX-Aru-Proof: {proof}\r\nContent-Length: 0\r\n\r\n", "a".repeat(32))
        }
        for make in answers {
            let (mut other, hook) = pair();
            let t = std::thread::spawn(move || greet(&hook, SECRET));
            let (_, hello, _) = read_request(&mut other).unwrap();
            let port = other.peer_addr().unwrap().port();
            other.write_all(make(port, &hello["x-aru-nonce"]).as_bytes()).unwrap();
            assert_eq!(t.join().unwrap(), None);
            let mut rest = String::new();
            other.read_to_string(&mut rest).unwrap();
            assert_eq!(rest, "");
        }
        // The same words as in opencode_plugin.js and agents-smoke/aru.mjs.
        assert_eq!(proof("k", "aru", 1, "h", "a"), "87436d77338f60a887fc16601ee683067e85e2180e0da0da81ee645c2c7a3691");
    }
}
