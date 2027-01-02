//! First run v2's sign-in (Arugula #2449): Continue with GitHub inside the
//! app, not in the person's browser. Signing up and signing in are one
//! step there (control makes the account on a first GitHub sign-in), and
//! nothing hands back from a browser.
//!
//! The daemon's page (its first-run screen, behind `first_run_v2`) starts
//! the machine's join and hands its link here (`first_run_signin`). The app
//! makes a nonce it keeps, and asks control for a sign-in ticket as
//! `cloud_signin` does, with `auto`: the nonce's hash and the join's code.
//! It opens control's page on the join's link with `&app=<ticket>.<nonce>`
//! (or `#app=<ticket>.<nonce>` once the machine is in):
//! - on macOS in a sign-in sheet over the app's window
//!   (`ASWebAuthenticationSession`, `sheet`): Safari's session, so GitHub's
//!   own sign-in and passkeys are there, and someone signed in to GitHub
//!   picks their account once;
//! - elsewhere in a private window of the app's own (`window`).
//!
//! What lets that page add the machine and allow the ticket without asking
//! is control's word, never the page's: it sends `/auth/github` the ticket
//! and the nonce, control checks the nonce against the ticket's hash, asks
//! GitHub to show its account picker (a person's click), and marks the
//! session it makes as signed in for that ticket. Only then does
//! `GET /api/app-login/{id}` say `auto` (and which join), and the page skips
//! Add and Allow. The same link anywhere else, or a control from before,
//! asks as it always has (`web/src/shell/trust/`, docs/first-run-v2.md).
//!
//! Allowing sends the page to the app's loopback port with the grant. The
//! app's listener takes it (`cloud::await_grant`), whose page then opens
//! `arugula://signed-in`, the sheet's callback, which ends the sheet; the
//! window catches the navigation instead and never loads it. The window
//! that asked then redeems the grant on control's page (`#app-redeem=`), as
//! a browser's hand-over does. The grant is worth nothing without the
//! verifier only the app holds (RFC 8252).
//!
//! What this doesn't stop: a program on the same computer, running as the
//! person, can run this same flow itself (mint a ticket and a nonce, open
//! a sheet). What stands in its way is a person's click: macOS's "wants to
//! use … to sign in" and GitHub's account picker, as the Allow prompt is
//! today.

use std::{
    sync::Mutex,
    time::{Duration, Instant},
};

use tauri::{AppHandle, Manager};

use crate::cloud;

/// Where the app hears its grant (control's `app_login.rs`).
const LOOPBACK_PATH: &str = "/arugula-signin";

/// How long after the sign-in ends the join it made still counts as its
/// own (`busy`): `follow_join` looks every two seconds.
const SETTLING: Duration = Duration::from_secs(10);

/// The sign-in's state: under way, or ended at.
enum State {
    Open,
    Closed(Instant),
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

/// Whether the in-app sign-in is under way, or just ended: the machine's
/// join it makes is its own, so `follow_join` moves no window for it and
/// starts no sign-in of its own (`cloud::joined_here`).
pub fn busy() -> bool {
    match &*STATE.lock().unwrap() {
        Some(State::Open) => true,
        Some(State::Closed(at)) => at.elapsed() < SETTLING,
        None => false,
    }
}

fn closed() {
    *STATE.lock().unwrap() = Some(State::Closed(Instant::now()));
}

/// What the daemon's page hands over: the control (its origin), and the
/// join's code when it's the machine's join link
/// (`https://control/#join=CODE.SECRET`), or none for the control alone,
/// whose machine is in already. Web pages only.
fn asked(url: &str) -> Result<(String, Option<String>), String> {
    let u: tauri::Url = url.parse().map_err(|e| format!("not a URL: {e}"))?;
    if !matches!(u.scheme(), "http" | "https") || u.host_str().is_none() {
        return Err("the sign-in is on a web page, with http or https".into());
    }
    let control = u.origin().ascii_serialization();
    if let Some(whole) = u.fragment().and_then(|f| f.strip_prefix("join=")) {
        let (code, secret) = whole.split_once('.').ok_or("the join's link has no secret")?;
        let ok = |s: &str| !s.is_empty() && s.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-');
        if !ok(code) || !ok(secret) {
            return Err("that isn't a machine's join link".into());
        }
        return Ok((control, Some(code.to_owned())));
    }
    if u.path() != "/" || u.query().is_some() || u.fragment().is_some() {
        return Err("that's neither control nor a machine's join link".into());
    }
    Ok((control, None))
}

/// The page the sign-in opens: the join's link with the app's ticket and
/// nonce, or the ticket's page.
fn opens(url: &str, control: &str, join: bool, ticket: &str, nonce: &str) -> tauri::Url {
    let to = if join { format!("{url}&app={ticket}.{nonce}") } else { format!("{control}/#app={ticket}.{nonce}") };
    to.parse().unwrap()
}

/// The ticket's `auto`: what control checks before the page may skip Add
/// and Allow.
fn auto(nonce: &str, join: Option<&str>) -> serde_json::Value {
    use sha2::{Digest, Sha256};
    serde_json::json!({ "nonce": cloud::hex(&Sha256::digest(nonce.as_bytes())), "join": join })
}

/// Whether the window is going to the app's loopback port with ticket
/// `id`'s grant, and the grant if so.
#[cfg_attr(target_os = "macos", allow(dead_code))]
fn caught(url: &tauri::Url, port: u16, id: &str) -> Option<String> {
    if url.scheme() != "http" || url.host_str() != Some("127.0.0.1") || url.port() != Some(port) {
        return None;
    }
    if url.path() != LOOPBACK_PATH {
        return None;
    }
    let param = |k: &str| url.query_pairs().find(|(q, _)| q == k).map(|(_, v)| v.into_owned());
    if param("ticket").as_deref() != Some(id) {
        return None;
    }
    param("grant").filter(|g| !g.is_empty() && g.bytes().all(|c| c.is_ascii_hexdigit()))
}

/// Whether the window's going to the app's loopback port at all: with no
/// grant for this ticket, it doesn't load either.
#[cfg_attr(target_os = "macos", allow(dead_code))]
fn loopback(url: &tauri::Url, port: u16) -> bool {
    url.host_str() == Some("127.0.0.1") && url.port() == Some(port)
}

/// The controls the daemon names for this machine (`GET /api/setup`'s
/// `control`): the one it's joined to, the one it joins, and its join's
/// link's. The sign-in opens on no other. Blocks on the network.
fn daemon_controls() -> Vec<String> {
    let mut req = ureq::get(&format!("{}/api/setup?part=control", crate::page()))
        .config()
        .timeout_global(Some(Duration::from_secs(10)))
        .build();
    if let Some(b) = crate::bearer() {
        req = req.header("Authorization", &b);
    }
    let Some(v) = req.call().ok().and_then(|mut r| r.body_mut().read_json::<serde_json::Value>().ok()) else {
        return Vec::new();
    };
    named(&v["control"])
}

/// The controls' origins in `setup`'s `control`.
fn named(c: &serde_json::Value) -> Vec<String> {
    [&c["joined"], &c["url"], &c["pending"]["approve"]]
        .into_iter()
        .filter_map(|u| u.as_str()?.parse::<tauri::Url>().ok())
        .map(|u| u.origin().ascii_serialization())
        .collect()
}

/// What the app keeps while its sign-in runs: the window that asked, and
/// what redeems the grant there.
#[derive(Clone)]
struct Asked {
    app: AppHandle,
    opener: String,
    control: String,
    id: String,
    verifier: String,
}

/// The grant is in: the sign-in closes, and the window that asked redeems
/// it. Once per ticket, whichever way it came.
fn finish(a: &Asked, grant: &str) {
    static DONE: Mutex<Option<String>> = Mutex::new(None);
    {
        let mut done = DONE.lock().unwrap();
        if done.as_deref() == Some(a.id.as_str()) {
            return;
        }
        *done = Some(a.id.clone());
    }
    let redeem = cloud::redeem_url(&a.control, &a.id, grant, &a.verifier);
    cloud::set_signed_in(&a.app, &a.control, true);
    cloud::set_local_only(&a.app, None);
    let (h, opener) = (a.app.clone(), a.opener.clone());
    // The sign-in closes at once, and the window that asked says it's
    // finishing (Arugula #2450).
    let (h1, opener1) = (h.clone(), opener.clone());
    let _ = a.app.run_on_main_thread(move || {
        #[cfg(target_os = "macos")]
        sheet::cancel();
        #[cfg(not(target_os = "macos"))]
        if let Some(w) = h1.get_webview_window(window::LABEL) {
            let _ = w.close();
        }
        if let Some(w) = h1.get_webview_window(&opener1) {
            let _ = w.eval(FINISHING);
        }
    });
    // Arugula #2450: it redeems only once the app knows its daemon joined
    // this control, with its id, which is what `own_daemon` answers with.
    // The platform page then reaches its machine through the app, as one of
    // its windows, from its first connect, never through control's relay,
    // where the join's remote input off (#2320) holds even its owner to
    // watching. Waited for on a thread of its own: this may be called in a
    // webview's navigation. After `JOINED_WAIT` it goes on regardless.
    let control = a.control.clone();
    let go = move || {
        if !joined_to(&control, cloud::local, JOINED_WAIT, JOINED_EVERY) {
            eprintln!("arugula: the daemon didn't say it joined {control} within {JOINED_WAIT:?}; going on");
        }
        let h2 = h.clone();
        let _ = h.run_on_main_thread(move || {
            if let Some(w) = h2.get_webview_window(&opener) {
                let _ = w.navigate(redeem);
                let _ = w.set_focus();
            }
            closed();
        });
    };
    if let Err(e) = std::thread::Builder::new().name("signin-joined".into()).spawn(go) {
        eprintln!("arugula: couldn't wait for the join: {e}");
    }
}

/// How long the sign-in waits for the daemon to say it joined before the
/// window goes on regardless (Arugula #2450): the page's start waits for
/// the app's own machine too (`StaffAuto`).
const JOINED_WAIT: Duration = Duration::from_secs(10);
const JOINED_EVERY: Duration = Duration::from_millis(250);

/// What the window that asked shows while the join lands (Arugula #2450):
/// its page hears it and says "Finishing sign-in…" (shell/ui/first-run.tsx).
const FINISHING: &str = "window.dispatchEvent(new Event('arugula:signin-finishing'))";

/// Whether the daemon, as `read` reads it (`cloud::local`), says it's
/// joined to `control` with its id, within `bound`, asking every `every`.
fn joined_to(control: &str, mut read: impl FnMut() -> cloud::Local, bound: Duration, every: Duration) -> bool {
    let want = control.trim_end_matches('/');
    let until = Instant::now() + bound;
    loop {
        let l = read();
        if l.id.is_some() && l.control.as_deref().map(|c| c.trim_end_matches('/')) == Some(want) {
            return true;
        }
        if Instant::now() + every > until {
            return false;
        }
        std::thread::sleep(every);
    }
}

/// Continue with GitHub (First run v2, Arugula #2449): the sign-in, for
/// `url` (the machine's join link, or its control once it's in). The window
/// that asked is signed in when it's done.
#[tauri::command]
pub async fn first_run_signin(app: AppHandle, window: tauri::WebviewWindow, url: String) -> Result<(), String> {
    if !crate::first_run_v2() {
        return Err("this sign-in is First run v2's, and its switch is off".into());
    }
    let (control, join) = asked(&url)?;
    let mut secret = [0u8; 32];
    getrandom::fill(&mut secret).map_err(|e| e.to_string())?;
    let nonce = cloud::hex(&secret);
    let (c, a) = (control.clone(), auto(&nonce, join.as_deref()));
    let t = tauri::async_runtime::spawn_blocking(move || {
        if !daemon_controls().contains(&c) {
            return Err(format!("this machine doesn't sign in at {c}"));
        }
        cloud::ticket(&c, Some(a))
    })
    .await
    .map_err(|e| e.to_string())??;
    let port = t.listener.local_addr().map_err(|e| e.to_string())?.port();
    let to = opens(&url, &control, join.is_some(), &t.id, &nonce);
    let asked = Asked { app: app.clone(), opener: window.label().to_owned(), control, id: t.id, verifier: t.verifier };
    *STATE.lock().unwrap() = Some(State::Open);
    // The port stays the app's while the sign-in runs: the sheet hands the
    // grant to it.
    let (listener, heard) = (t.listener, asked.clone());
    std::thread::Builder::new()
        .name("signin".into())
        .spawn(move || {
            if let Some(grant) = cloud::await_grant(&listener, &heard.id) {
                finish(&heard, &grant);
            }
        })
        .map_err(|e| e.to_string())?;
    app.run_on_main_thread(move || {
        #[cfg(target_os = "macos")]
        let opened = {
            let _ = port;
            sheet::start(&asked, &to)
        };
        #[cfg(not(target_os = "macos"))]
        let opened = window::open(&asked, to, port).map_err(|e| e.to_string());
        if let Err(e) = opened {
            eprintln!("arugula: opening the sign-in: {e}");
            closed();
        }
    })
    .map_err(|e| e.to_string())
}

/// Elsewhere than macOS: a private window of the app's own, over the one
/// that asked.
#[cfg(not(target_os = "macos"))]
mod window {
    use tauri::{Manager, WebviewUrl, WebviewWindowBuilder};

    use super::{Asked, caught, closed, finish, loopback};

    pub const LABEL: &str = "signin";

    pub fn open(a: &Asked, to: tauri::Url, port: u16) -> tauri::Result<()> {
        // Again: the one before goes, with its ticket.
        if let Some(w) = a.app.get_webview_window(LABEL) {
            let _ = w.destroy();
        }
        let done = a.clone();
        let built = WebviewWindowBuilder::new(&a.app, LABEL, WebviewUrl::External(to))
            .title("Sign in to Arugula")
            .inner_size(520.0, 720.0)
            .center()
            // Its own cookies, gone when it closes: a sign-in here never
            // signs the app's other windows in as a browser.
            .incognito(true)
            .on_new_window(|url, _| {
                crate::open_outside(&url);
                tauri::webview::NewWindowResponse::Deny
            })
            .on_navigation(move |url| {
                if let Some(grant) = caught(url, port, &done.id) {
                    finish(&done, &grant);
                    return false;
                }
                !loopback(url, port) && matches!(url.scheme(), "http" | "https" | "about")
            });
        let built = match a.app.get_webview_window(&a.opener) {
            Some(p) => built.parent(&p)?,
            None => built,
        };
        let w = built.build()?;
        w.on_window_event(|e| {
            if let tauri::WindowEvent::Destroyed = e {
                closed();
            }
        });
        Ok(())
    }
}

/// macOS: a sign-in sheet over the window that asked
/// (`ASWebAuthenticationSession`), on Safari's session. Its callback scheme
/// is the app's own, `arugula:`: the grant's page opens `arugula://signed-in`
/// once the app has the grant, which ends the sheet.
#[cfg(target_os = "macos")]
mod sheet {
    use std::cell::RefCell;

    use block2::RcBlock;
    use objc2::{
        AllocAnyThread, DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send,
        rc::Retained,
        runtime::{NSObject, NSObjectProtocol, ProtocolObject},
    };
    use objc2_app_kit::NSWindow;
    use objc2_authentication_services::{
        ASPresentationAnchor, ASWebAuthenticationPresentationContextProviding, ASWebAuthenticationSession,
    };
    use objc2_foundation::{NSError, NSString, NSURL};
    use tauri::Manager;

    use super::{Asked, closed};

    define_class!(
        // SAFETY: NSObject has no subclassing requirements; the window it
        // holds is the app's, used on the main thread only.
        #[unsafe(super(NSObject))]
        #[thread_kind = MainThreadOnly]
        #[name = "ArugulaSignInAnchor"]
        #[ivars = Retained<NSWindow>]
        struct Anchor;

        unsafe impl NSObjectProtocol for Anchor {}

        unsafe impl ASWebAuthenticationPresentationContextProviding for Anchor {
            // SAFETY: the signature AuthenticationServices calls.
            #[unsafe(method_id(presentationAnchorForWebAuthenticationSession:))]
            fn anchor(&self, _session: &ASWebAuthenticationSession) -> Retained<ASPresentationAnchor> {
                Retained::into_super(Retained::into_super(self.ivars().clone()))
            }
        }
    );

    /// The sheet and its anchor, held while it shows (the session holds its
    /// provider weakly).
    type Showing = (Retained<ASWebAuthenticationSession>, Retained<Anchor>);

    thread_local! {
        static SHEET: RefCell<Option<Showing>> = const { RefCell::new(None) };
    }

    /// Open the sheet on `to`, over the window that asked. On the main thread.
    pub fn start(a: &Asked, to: &tauri::Url) -> Result<(), String> {
        let mtm = MainThreadMarker::new().ok_or("not on the main thread")?;
        cancel();
        let w = a.app.get_webview_window(&a.opener).ok_or("the window that asked is gone")?;
        let ptr = w.ns_window().map_err(|e| e.to_string())?;
        // SAFETY: the window's NSWindow, on the main thread, while it lives;
        // retained here for the sheet's anchor.
        let ns: Retained<NSWindow> =
            unsafe { Retained::retain(ptr.cast::<NSWindow>()) }.ok_or("the window has no NSWindow")?;
        let anchor = mtm.alloc::<Anchor>().set_ivars(ns);
        // SAFETY: NSObject's init.
        let anchor: Retained<Anchor> = unsafe { msg_send![super(anchor), init] };
        let url = NSURL::URLWithString(&NSString::from_str(to.as_str())).ok_or("not a URL")?;
        let done = RcBlock::new(|_url: *mut NSURL, _err: *mut NSError| {
            // Ended: the grant came (and the app cancelled it), or the
            // person closed it. The grant's thread does the rest.
            SHEET.with(|s| s.borrow_mut().take());
            closed();
        });
        // SAFETY: a session for an http(s) URL with the app's scheme; the
        // session copies its completion block.
        #[allow(deprecated)]
        let session = unsafe {
            ASWebAuthenticationSession::initWithURL_callbackURLScheme_completionHandler(
                ASWebAuthenticationSession::alloc(),
                &url,
                Some(&NSString::from_str("arugula")),
                RcBlock::as_ptr(&done),
            )
        };
        // SAFETY: setters before start, on the main thread.
        unsafe {
            session.setPresentationContextProvider(Some(ProtocolObject::from_ref(&*anchor)));
            session.setPrefersEphemeralWebBrowserSession(false);
        }
        SHEET.with(|s| *s.borrow_mut() = Some((session.clone(), anchor)));
        // SAFETY: started once.
        if !unsafe { session.start() } {
            SHEET.with(|s| s.borrow_mut().take());
            return Err("macOS didn't open the sign-in".into());
        }
        Ok(())
    }

    /// Close the sheet, if it shows. On the main thread.
    pub fn cancel() {
        if let Some((s, _)) = SHEET.with(|s| s.borrow_mut().take()) {
            // SAFETY: cancelling a started session, on the main thread.
            unsafe { s.cancel() };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn url(s: &str) -> tauri::Url {
        s.parse().unwrap()
    }

    /// The join's link opens with the ticket and nonce after it; a control
    /// alone opens its ticket's page. Nothing else is asked for.
    #[test]
    fn it_opens_the_join_or_the_tickets_page() {
        let join = "https://control.test/#join=ABCD-EFGH.JKMN-PQRS";
        assert_eq!(asked(join), Ok(("https://control.test".to_owned(), Some("ABCD-EFGH".to_owned()))));
        assert_eq!(
            opens(join, "https://control.test", true, "t1", "n1").as_str(),
            "https://control.test/#join=ABCD-EFGH.JKMN-PQRS&app=t1.n1"
        );
        assert_eq!(asked("https://control.test"), Ok(("https://control.test".to_owned(), None)));
        assert_eq!(asked("http://127.0.0.1:9000/"), Ok(("http://127.0.0.1:9000".to_owned(), None)));
        assert_eq!(
            opens("https://control.test", "https://control.test", false, "t1", "n1").as_str(),
            "https://control.test/#app=t1.n1"
        );
        for no in [
            "file:///etc/passwd",
            "javascript:alert(1)",
            "https://control.test/elsewhere",
            "https://control.test/#app=x",
            "https://control.test/#join=ABCD",
            "https://control.test/#join=AB.CD&app=x.y",
            "nope",
        ] {
            assert!(asked(no).is_err(), "{no}");
        }
    }

    /// Control gets the nonce's hash and the join's code, never the nonce.
    #[test]
    fn the_ticket_carries_the_nonces_hash_and_the_join() {
        let a = auto("n1", Some("ABCD-EFGH"));
        assert_eq!(a["join"], "ABCD-EFGH");
        let h = a["nonce"].as_str().unwrap();
        assert_eq!(h.len(), 64);
        assert_ne!(h, "n1");
        assert_eq!(auto("n1", None)["join"], serde_json::Value::Null);
    }

    /// The grant for this ticket on this port is caught; anything else
    /// isn't, and the port never loads.
    #[test]
    fn it_catches_the_grant_for_its_ticket() {
        let at = url("http://127.0.0.1:50123/arugula-signin?ticket=t1&grant=ab12");
        assert_eq!(caught(&at, 50123, "t1").as_deref(), Some("ab12"));
        assert_eq!(caught(&at, 50124, "t1"), None, "another port");
        assert_eq!(caught(&at, 50123, "t2"), None, "another ticket");
        assert_eq!(caught(&url("http://127.0.0.1:50123/arugula-signin?ticket=t1&grant=zz"), 50123, "t1"), None);
        assert_eq!(caught(&url("http://127.0.0.1:50123/arugula-signin?ticket=t1&grant="), 50123, "t1"), None);
        assert_eq!(caught(&url("http://127.0.0.1:50123/other?ticket=t1&grant=ab"), 50123, "t1"), None);
        assert_eq!(caught(&url("https://control.test/arugula-signin?ticket=t1&grant=ab"), 50123, "t1"), None);
        assert!(loopback(&at, 50123));
        assert!(!loopback(&url("https://github.com/login"), 50123));
    }

    /// Only the controls the daemon names, as origins.
    #[test]
    fn it_signs_in_only_where_the_daemon_says() {
        let c = serde_json::json!({
            "joined": "https://control.test/",
            "url": "http://127.0.0.1:9000",
            "pending": { "approve": "https://join.test/#join=AB.CD" },
        });
        assert_eq!(named(&c), ["https://control.test", "http://127.0.0.1:9000", "https://join.test"]);
        assert!(named(&serde_json::json!({})).is_empty());
    }

    /// Arugula #2450: the window redeems once the daemon says it's joined
    /// to this control with its id; with none by the bound, it goes on.
    #[test]
    fn it_waits_for_the_join_then_goes_on_regardless() {
        let local = |control: Option<&str>, id: Option<&str>| cloud::Local {
            control: control.map(str::to_owned),
            id: id.map(str::to_owned),
            ..Default::default()
        };
        let every = Duration::from_millis(5);
        // Joined on the third reading, this control (a trailing slash aside).
        let mut reads = 0;
        let read = || {
            reads += 1;
            match reads {
                1 => local(None, None),
                2 => local(Some("https://control.test"), None),
                _ => local(Some("https://control.test/"), Some("m1")),
            }
        };
        assert!(joined_to("https://control.test", read, Duration::from_secs(5), every));
        assert_eq!(reads, 3);
        // Another control's id, or none ever: it gives up at the bound.
        let bound = Duration::from_millis(60);
        let at = Instant::now();
        assert!(!joined_to("https://control.test", || local(Some("https://other.test"), Some("m1")), bound, every));
        let took = at.elapsed();
        assert!(took >= bound - every && took < bound + Duration::from_millis(200), "{took:?}");
    }

    #[test]
    fn it_is_busy_while_open_and_just_after() {
        *STATE.lock().unwrap() = Some(State::Open);
        assert!(busy());
        closed();
        assert!(busy());
        *STATE.lock().unwrap() = Some(State::Closed(Instant::now() - SETTLING));
        assert!(!busy());
    }
}
