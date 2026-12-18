//! This machine's own daemon, for control's page (Arugula #1861). Control's
//! page reaches every machine through control with machine tokens, and
//! with remote input off a machine holds those to a viewer: they name the
//! account, not the device. So the app carries control's page's channel to
//! this machine itself: the page's channel frames (Noise, sealed end to end
//! between the page and the daemon) go over the app's IPC, and the app
//! sends them on to the daemon's `/e2e` on loopback with the window key.
//! The daemon counts such a channel as one of the machine's own windows
//! only from loopback, with that key and a machine token of its own, and
//! gives it no more than the token's role (`server::own_window` in
//! crates/daemon).
//!
//! A page can't open loopback itself: WebKit (the macOS and Linux windows)
//! won't let an https page reach `ws://127.0.0.1`. And this way the window
//! key never reaches the page: the app makes it from the daemon's local
//! token, in the owner's state directory, when it dials.
//!
//! The bridge is narrow: it dials only this machine's daemon's `/e2e` (the
//! page names no address), carries opaque frames and nothing else, answers
//! only control's page and the platform page it names (the window's origin,
//! and the asking frame's when the call says it), keeps at most
//! [`PER_WINDOW`] sockets for a window, and closes them when its page goes
//! (`close_window`: a new page loads, the window closes).
//!
//! The platform page too (Arugula #2400): signed in, the app shows it, not
//! control's page, and it reaches the app's own machine the same way.
//! Either page's CSP keeps Tauri's IPC protocol out (`connect-src`), so
//! Tauri falls back to postMessage: a call then carries no `Origin` and a
//! frame comes as an array of numbers, not raw bytes. Only the window's
//! main frame can call at all (Tauri's invoke key is in no other frame,
//! and its ACL grants these to the two origins only), so a call without
//! an `Origin` is the window's page's.

use std::{
    collections::{BTreeMap, HashMap},
    io::ErrorKind,
    net::{TcpStream, ToSocketAddrs},
    sync::{
        Mutex,
        atomic::{AtomicU32, Ordering},
        mpsc,
    },
    time::Duration,
};

use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tauri::ipc::{Channel, InvokeBody, InvokeResponseBody, Request};
use tungstenite::Message;

/// The most sockets one window keeps: its client for this machine, and the
/// odd one beside it (a summary's), with room for one reconnecting.
pub const PER_WINDOW: usize = 4;

/// How long dialing the daemon may take.
const DIAL: Duration = Duration::from_millis(1500);

/// How long a socket's thread waits for the daemon before it sends what
/// the page queued: the most a frame from the page waits.
const POLL: Duration = Duration::from_millis(4);

/// What goes to a socket's thread.
enum Out {
    /// A frame from the page, `seq` in the order the page sent it.
    Frame(u64, Vec<u8>),
    Close,
}

struct Open {
    id: u32,
    tx: mpsc::Sender<Out>,
}

/// The open sockets, by window label.
static OPEN: Mutex<BTreeMap<String, Vec<Open>>> = Mutex::new(BTreeMap::new());
static NEXT: AtomicU32 = AtomicU32::new(1);

/// The page is one of `ours` (control's and the platform page's exact
/// origins), and so is the frame that asks when it says (`Origin`, over
/// Tauri's IPC protocol): `window`, the window's page; `frame`, the asking
/// frame's `Origin`, none over postMessage.
fn our_page(window: &str, frame: Option<&str>, ours: &[String]) -> bool {
    ours.iter().any(|o| o == window) && frame.is_none_or(|f| f == window)
}

/// [`our_page`] for a command: Tauri lets only those origins call these
/// (`allow_control`), and this checks again, the window too.
fn asked_by_our_page(window: &tauri::WebviewWindow, request: &Request<'_>) -> Result<(), String> {
    let page = window.url().map_err(|e| e.to_string())?.origin().ascii_serialization();
    let ours = crate::platform::window_origins(crate::cloud::control().as_deref(), crate::cloud::platform().as_ref());
    let frame = request.headers().get("origin").and_then(|o| o.to_str().ok());
    if !our_page(&page, frame, &ours) {
        return Err("only control's page and its platform page ask that".into());
    }
    Ok(())
}

/// A frame from the page: raw bytes over Tauri's IPC protocol, an array of
/// numbers over postMessage.
fn frame_of(body: &InvokeBody) -> Result<Vec<u8>, String> {
    match body {
        InvokeBody::Raw(f) => Ok(f.clone()),
        InvokeBody::Json(v) => serde_json::from_value(v.clone()).map_err(|_| "a frame is bytes".into()),
    }
}

/// `{ id }`: this machine's id in control, when the app can carry a channel
/// to its daemon (`own_open`): joined to the control whose page asks, with a
/// daemon on loopback that says its id. None otherwise.
#[tauri::command]
pub fn own_daemon(window: tauri::WebviewWindow, request: Request<'_>) -> Result<Option<Value>, String> {
    asked_by_our_page(&window, &request)?;
    let local = crate::cloud::cached();
    let Some(id) = local.id else { return Ok(None) };
    if local.control != crate::cloud::control() || crate::local_token().is_none() || loopback(crate::addr()).is_none() {
        return Ok(None);
    }
    Ok(Some(json!({ "id": id })))
}

/// Open a socket to this machine's daemon's `/e2e`, for the page's channel:
/// its id. `events` hears `{ "open": true }` once it's up and
/// `{ "closed": why }` once it's gone (or never came up); `frames` the
/// daemon's frames, as they come.
#[tauri::command]
pub fn own_open(
    window: tauri::WebviewWindow,
    request: Request<'_>,
    events: Channel<Value>,
    frames: Channel<InvokeResponseBody>,
) -> Result<u32, String> {
    asked_by_our_page(&window, &request)?;
    let token = crate::local_token().ok_or("this machine's daemon has no local token")?;
    let (host, port) = loopback(crate::addr()).ok_or("this machine's daemon isn't on loopback")?;
    let url = format!("ws://{host}:{port}/e2e?arugula_key={}", window_key(&token));
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    let (tx, rx) = mpsc::channel();
    {
        let mut open = OPEN.lock().unwrap();
        let mine = open.entry(window.label().to_owned()).or_default();
        if mine.len() >= PER_WINDOW {
            return Err(format!("this window has {PER_WINDOW} channels to its machine already"));
        }
        mine.push(Open { id, tx });
    }
    let label = window.label().to_owned();
    std::thread::spawn(move || {
        let why = carry(
            &host,
            port,
            &url,
            || events.send(json!({ "open": true })).is_ok(),
            |f| frames.send(InvokeResponseBody::Raw(f)).is_ok(),
            rx,
        );
        forget(&label, id);
        let _ = events.send(json!({ "closed": why }));
    });
    Ok(id)
}

/// A frame from the page for socket `x-own-id`, `x-own-seq` its place in
/// the order the page sent them (IPC calls may arrive out of order): the
/// request's raw body.
#[tauri::command]
pub fn own_send(window: tauri::WebviewWindow, request: Request<'_>) -> Result<(), String> {
    asked_by_our_page(&window, &request)?;
    let header = |name: &str| -> Result<u64, String> {
        request
            .headers()
            .get(name)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.parse().ok())
            .ok_or_else(|| format!("no {name}"))
    };
    let (id, seq) = (header("x-own-id")?, header("x-own-seq")?);
    send(window.label(), id as u32, Out::Frame(seq, frame_of(request.body())?))
}

/// Close socket `id`.
#[tauri::command]
pub fn own_close(window: tauri::WebviewWindow, request: Request<'_>, id: u32) -> Result<(), String> {
    asked_by_our_page(&window, &request)?;
    let _ = send(window.label(), id, Out::Close);
    forget(window.label(), id);
    Ok(())
}

/// Close every socket window `label` opened: its page went (another loaded,
/// or the window closed).
pub fn close_window(label: &str) {
    for o in OPEN.lock().unwrap().remove(label).unwrap_or_default() {
        let _ = o.tx.send(Out::Close);
    }
}

fn send(label: &str, id: u32, out: Out) -> Result<(), String> {
    let open = OPEN.lock().unwrap();
    let o = open.get(label).and_then(|v| v.iter().find(|o| o.id == id)).ok_or("no such channel")?;
    o.tx.send(out).map_err(|_| "that channel closed".into())
}

fn forget(label: &str, id: u32) {
    let mut open = OPEN.lock().unwrap();
    if let Some(v) = open.get_mut(label) {
        v.retain(|o| o.id != id);
        if v.is_empty() {
            open.remove(label);
        }
    }
}

/// Dial the daemon and carry frames both ways until either side ends: why
/// it ended. `opened` and `frame` are the page's (false: it went).
fn carry(
    host: &str,
    port: u16,
    url: &str,
    opened: impl FnOnce() -> bool,
    frame: impl Fn(Vec<u8>) -> bool,
    rx: mpsc::Receiver<Out>,
) -> String {
    let dial = || -> Result<tungstenite::WebSocket<TcpStream>, String> {
        let addr = (host.trim_start_matches('[').trim_end_matches(']'), port)
            .to_socket_addrs()
            .map_err(|e| e.to_string())?
            .next()
            .ok_or("no address")?;
        let tcp = TcpStream::connect_timeout(&addr, DIAL).map_err(|e| format!("couldn't reach the daemon: {e}"))?;
        tcp.set_nodelay(true).ok();
        tcp.set_read_timeout(Some(DIAL)).ok();
        let (ws, _) = tungstenite::client(url, tcp).map_err(|e| format!("the daemon said no: {e}"))?;
        ws.get_ref().set_read_timeout(Some(POLL)).map_err(|e| e.to_string())?;
        Ok(ws)
    };
    let mut ws = match dial() {
        Ok(ws) => ws,
        Err(why) => return why,
    };
    if !opened() {
        return "the page went".into();
    }
    let mut order = Order::default();
    loop {
        loop {
            match rx.try_recv() {
                Ok(Out::Frame(seq, f)) => {
                    for f in order.take(seq, f) {
                        if let Err(e) = ws.send(Message::Binary(f.into())) {
                            return format!("sending: {e}");
                        }
                    }
                }
                Ok(Out::Close) | Err(mpsc::TryRecvError::Disconnected) => {
                    let _ = ws.close(None);
                    let _ = ws.flush();
                    return "closed".into();
                }
                Err(mpsc::TryRecvError::Empty) => break,
            }
        }
        match ws.read() {
            Ok(Message::Binary(b)) => {
                if !frame(b.to_vec()) {
                    let _ = ws.close(None);
                    return "the page went".into();
                }
            }
            Ok(Message::Close(_)) => return "the daemon closed it".into(),
            Ok(_) => {}
            Err(tungstenite::Error::Io(e)) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {}
            Err(e) => return e.to_string(),
        }
    }
}

/// The page's frames in the order it sent them, from IPC calls that may
/// arrive out of it: numbered from 0.
#[derive(Default)]
struct Order {
    next: u64,
    early: HashMap<u64, Vec<u8>>,
}

impl Order {
    /// Frame `seq` arrived: what may go now, in order.
    fn take(&mut self, seq: u64, frame: Vec<u8>) -> Vec<Vec<u8>> {
        if seq < self.next {
            return Vec::new();
        }
        self.early.insert(seq, frame);
        let mut out = Vec::new();
        while let Some(f) = self.early.remove(&self.next) {
            out.push(f);
            self.next += 1;
        }
        out
    }
}

/// The daemon's window key for `token`: `localauth::window_key` in
/// crates/daemon, which takes no other.
fn window_key(token: &str) -> String {
    let mut h = Sha256::new();
    h.update(b"arugula window key\0");
    h.update(token.trim().as_bytes());
    let hex: String = h.finalize().iter().map(|b| format!("{b:02x}")).collect();
    format!("ilw_{hex}")
}

/// Where on loopback the daemon at `addr` (`host:port`) is: listening on
/// loopback or on every address. One on another address only would see the
/// app come from that one, not loopback, so there's none.
fn loopback(addr: &str) -> Option<(String, u16)> {
    let (host, port) = addr.rsplit_once(':')?;
    let port: u16 = port.parse().ok()?;
    let host = match host.trim_start_matches('[').trim_end_matches(']') {
        "localhost" | "0.0.0.0" => "127.0.0.1",
        "::1" | "::" => "[::1]",
        h if h.parse::<std::net::Ipv4Addr>().is_ok_and(|ip| ip.is_loopback()) => "127.0.0.1",
        _ => return None,
    };
    Some((host.to_owned(), port))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_window_key_is_the_daemons() {
        // crates/daemon's localauth tests pin the same value.
        assert_eq!(window_key(" tok\n"), "ilw_f8d0c6ba432b9651c0dff017b90c7ba7e978125f8e9e40e975192d621b2fc963");
    }

    #[test]
    fn only_a_daemon_on_loopback_is_reached_there() {
        let at = |a: &str| loopback(a).map(|(h, p)| format!("{h}:{p}"));
        assert_eq!(at("127.0.0.1:7681").as_deref(), Some("127.0.0.1:7681"));
        assert_eq!(at("localhost:7681").as_deref(), Some("127.0.0.1:7681"));
        assert_eq!(at("0.0.0.0:7682").as_deref(), Some("127.0.0.1:7682"));
        assert_eq!(at("[::1]:7681").as_deref(), Some("[::1]:7681"));
        assert_eq!(at("100.64.0.3:7681"), None, "a tailnet address only");
        assert_eq!(at("box.tail.ts.net:7681"), None);
        assert_eq!(at("127.0.0.1"), None);
    }

    #[test]
    fn only_control_s_page_and_the_platform_page_use_the_bridge() {
        let ours = crate::platform::window_origins(
            Some("https://control.arugula.io"),
            crate::platform::origin("https://app.arugula.io").as_ref(),
        );
        for page in ["https://control.arugula.io", "https://app.arugula.io"] {
            assert!(our_page(page, Some(page), &ours), "{page}");
            // Over postMessage (the pages' CSP keeps Tauri's protocol
            // out): no Origin, the window's main frame (#2400).
            assert!(our_page(page, None, &ours), "{page}, over postMessage");
            // A block's frame in it: another origin.
            assert!(!our_page(page, Some("https://p-1.arugula.run"), &ours));
        }
        // One of ours asking from the other's window.
        assert!(!our_page("https://app.arugula.io", Some("https://control.arugula.io"), &ours));
        // The daemon's own page, another site, a lookalike.
        assert!(!our_page("http://127.0.0.1:7681", Some("http://127.0.0.1:7681"), &ours));
        assert!(!our_page("http://127.0.0.1:7681", None, &ours));
        assert!(!our_page("https://arugula.io", None, &ours));
        assert!(!our_page("https://evil.example", Some("https://app.arugula.io"), &ours));
        assert!(!our_page("https://x.app.arugula.io", None, &ours));
        // Not joined: no control, so no origin of ours.
        assert!(!our_page("https://app.arugula.io", Some("https://app.arugula.io"), &[]));
    }

    #[test]
    fn a_frame_comes_raw_or_as_numbers() {
        assert_eq!(frame_of(&InvokeBody::Raw(vec![1, 2, 255])).unwrap(), vec![1, 2, 255]);
        assert_eq!(frame_of(&InvokeBody::Json(json!([1, 2, 255]))).unwrap(), vec![1, 2, 255]);
        assert!(frame_of(&InvokeBody::Json(json!([1, 256]))).is_err());
        assert!(frame_of(&InvokeBody::Json(json!({ "id": 1 }))).is_err());
        assert!(frame_of(&InvokeBody::Json(json!("AQI="))).is_err());
    }

    /// Against a daemon stand-in that answers each frame with itself,
    /// reversed: frames cross in order both ways, and a close ends it.
    #[test]
    #[allow(clippy::result_large_err)] // tungstenite's handshake callback
    fn frames_cross_to_the_daemon_and_back() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let daemon = std::thread::spawn(move || {
            let (tcp, _) = listener.accept().unwrap();
            let mut path = String::new();
            let mut ws = tungstenite::accept_hdr(tcp, |req: &tungstenite::handshake::server::Request, res| {
                path = req.uri().to_string();
                Ok(res)
            })
            .unwrap();
            while let Ok(m) = ws.read() {
                if let Message::Binary(b) = m {
                    let back: Vec<u8> = b.iter().rev().copied().collect();
                    ws.send(Message::Binary(back.into())).unwrap();
                }
            }
            path
        });
        let (tx, rx) = mpsc::channel();
        let got = std::sync::Arc::new(Mutex::new(Vec::new()));
        let seen = got.clone();
        let url = format!("ws://127.0.0.1:{port}/e2e?arugula_key=ilw_k");
        let carrier = std::thread::spawn(move || {
            carry(
                "127.0.0.1",
                port,
                &url,
                || true,
                move |f| {
                    seen.lock().unwrap().push(f);
                    true
                },
                rx,
            )
        });
        // Sent out of order, as IPC calls may arrive.
        tx.send(Out::Frame(1, vec![3, 4])).unwrap();
        tx.send(Out::Frame(0, vec![1, 2])).unwrap();
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while got.lock().unwrap().len() < 2 && std::time::Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(*got.lock().unwrap(), vec![vec![2, 1], vec![4, 3]]);
        tx.send(Out::Close).unwrap();
        assert_eq!(carrier.join().unwrap(), "closed");
        assert_eq!(daemon.join().unwrap(), "/e2e?arugula_key=ilw_k");
    }

    #[test]
    fn frames_go_in_the_order_the_page_sent_them() {
        let mut o = Order::default();
        assert_eq!(o.take(1, vec![1]), Vec::<Vec<u8>>::new());
        assert_eq!(o.take(0, vec![0]), vec![vec![0], vec![1]]);
        assert_eq!(o.take(2, vec![2]), vec![vec![2]]);
        assert_eq!(o.take(1, vec![9]), Vec::<Vec<u8>>::new(), "a repeat goes nowhere");
    }
}
