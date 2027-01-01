//! First run v2's sign-in (Arugula #2449): Continue with GitHub in a window
//! of the app's own, not the person's browser. Signing up and signing in
//! are one step there (control makes the account on a first GitHub
//! sign-in), and nothing hands back from a browser.
//!
//! The daemon's page (its first-run screen, behind `first_run_v2`) starts
//! the machine's join and hands its link here (`first_run_signin`). The app
//! asks control for a sign-in ticket, as `cloud_signin` does, and opens a
//! private window (no cookies kept, none shared with the app's windows) on
//! the join's link, or on the ticket's page when the machine is in
//! already. The window's pages hear `__arugulaApp.signIn` with the ticket:
//! control's page then goes straight to GitHub, adds the machine it signed
//! in for without asking (Arugula #2160), and allows the ticket without a
//! prompt (`web/src/shell/trust/`). Its last step sends the window to the
//! app's loopback port with the grant, and this window never loads it: the
//! navigation is caught here (`caught`), the window closes, and the window
//! that asked redeems the grant on control's page (`#app-redeem=`), as a
//! browser's hand-over does.
//!
//! The grant is still worth nothing without the verifier only the app
//! holds (RFC 8252), and the loopback port stays bound while the window is
//! open, so nothing else on the computer listens there.

use std::{
    sync::Mutex,
    time::{Duration, Instant},
};

use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};

use crate::cloud;

/// The sign-in window's label: one at a time.
const LABEL: &str = "signin";

/// Where the app hears its grant (control's `app_login.rs`).
const LOOPBACK_PATH: &str = "/arugula-signin";

/// How long after the window closes the join it made still counts as
/// this sign-in's (`busy`): `follow_join` looks every two seconds.
const SETTLING: Duration = Duration::from_secs(10);

/// The sign-in window's state: open since, or closed at.
enum State {
    Open,
    Closed(Instant),
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

/// Whether the in-app sign-in is under way, or just finished: the
/// machine's join it makes is its own, so `follow_join` moves no window
/// for it and starts no sign-in of its own (`cloud::joined_here`).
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

/// What the daemon's page hands over, as the sign-in window opens it: the
/// control (its origin), and whether that's the machine's join link
/// (`https://control/#join=CODE.SECRET`) or only the control, whose
/// machine is in already. Web pages only.
fn asked(url: &str) -> Result<(String, bool), String> {
    let u: tauri::Url = url.parse().map_err(|e| format!("not a URL: {e}"))?;
    if !matches!(u.scheme(), "http" | "https") || u.host_str().is_none() {
        return Err("the sign-in is on a web page, with http or https".into());
    }
    let control = u.origin().ascii_serialization();
    let join = u.fragment().is_some_and(|f| f.starts_with("join="));
    if !join && (u.path() != "/" || u.query().is_some() || u.fragment().is_some()) {
        return Err("that's neither control nor a machine's join link".into());
    }
    Ok((control, join))
}

/// The controls the daemon names for this machine (`GET /api/setup`'s
/// `control`): the one it's joined to, the one it joins, and its join's
/// link's. The sign-in window opens on no other. Blocks on the network.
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

/// The page the sign-in window opens: the join's link, or the ticket's
/// page on control.
fn opens(url: &str, control: &str, join: bool, ticket: &str) -> tauri::Url {
    let to = if join { url.to_owned() } else { format!("{control}/#app={ticket}") };
    to.parse().unwrap()
}

/// The window's pages hear it's the app's sign-in, for this ticket.
fn script(ticket: &str) -> String {
    format!(
        "{}\nwindow.__arugulaApp.signIn = {{ ticket: {} }};",
        cloud::init_script(false),
        serde_json::to_string(ticket).unwrap()
    )
}

/// Whether the window is going to the app's loopback port with ticket
/// `id`'s grant, and the grant if so.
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
fn loopback(url: &tauri::Url, port: u16) -> bool {
    url.host_str() == Some("127.0.0.1") && url.port() == Some(port)
}

/// Continue with GitHub (First run v2, Arugula #2449): the sign-in window,
/// for `url` (the machine's join link, or its control once it's in). The
/// window that asked is signed in when it's done.
#[tauri::command]
pub async fn first_run_signin(app: AppHandle, window: tauri::WebviewWindow, url: String) -> Result<(), String> {
    if !crate::first_run_v2() {
        return Err("this sign-in is First run v2's, and its switch is off".into());
    }
    let (control, join) = asked(&url)?;
    let c = control.clone();
    let t = tauri::async_runtime::spawn_blocking(move || {
        if !daemon_controls().contains(&c) {
            return Err(format!("this machine doesn't sign in at {c}"));
        }
        cloud::ticket(&c)
    })
    .await
    .map_err(|e| e.to_string())??;
    let port = t.listener.local_addr().map_err(|e| e.to_string())?.port();
    let to = opens(&url, &control, join, &t.id);
    let opener = window.label().to_owned();
    let parent = opener.clone();
    let (id, verifier, listener) = (t.id, t.verifier, t.listener);
    let a = app.clone();
    app.run_on_main_thread(move || {
        // Again: the one before goes, with its ticket.
        if let Some(w) = a.get_webview_window(LABEL) {
            let _ = w.destroy();
        }
        *STATE.lock().unwrap() = Some(State::Open);
        let done = a.clone();
        let nav_id = id.clone();
        let built = WebviewWindowBuilder::new(&a, LABEL, WebviewUrl::External(to))
            .title("Sign in to Arugula")
            .inner_size(520.0, 720.0)
            .center()
            // Its own cookies, gone when it closes: a GitHub sign-in here
            // never signs the app's other windows in as a browser.
            .incognito(true)
            .initialization_script(script(&id))
            .on_new_window(|url, _| {
                crate::open_outside(&url);
                tauri::webview::NewWindowResponse::Deny
            })
            .on_navigation(move |url| {
                if let Some(grant) = caught(url, port, &nav_id) {
                    let redeem = cloud::redeem_url(&control, &nav_id, &grant, &verifier);
                    cloud::set_signed_in(&done, &control, true);
                    cloud::set_local_only(&done, None);
                    let (h, opener) = (done.clone(), opener.clone());
                    let _ = done.run_on_main_thread(move || {
                        if let Some(w) = h.get_webview_window(LABEL) {
                            let _ = w.close();
                        }
                        if let Some(w) = h.get_webview_window(&opener) {
                            let _ = w.navigate(redeem);
                            let _ = w.set_focus();
                        }
                    });
                    return false;
                }
                !loopback(url, port) && matches!(url.scheme(), "http" | "https" | "about")
            });
        // Over the window that asked, and moving with it: it's the app's.
        let built = match a.get_webview_window(&parent) {
            Some(p) => built.parent(&p),
            None => Ok(built),
        };
        match built.and_then(|b| b.build()) {
            Ok(w) => {
                // The port stays ours while the window's open.
                let held = Mutex::new(Some(listener));
                w.on_window_event(move |e| {
                    if let tauri::WindowEvent::Destroyed = e {
                        held.lock().unwrap().take();
                        closed();
                    }
                });
            }
            Err(e) => {
                eprintln!("arugula: opening the sign-in window: {e}");
                closed();
            }
        }
    })
    .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn url(s: &str) -> tauri::Url {
        s.parse().unwrap()
    }

    /// The join's link opens as it is; a control alone opens its ticket's
    /// page. Nothing else is asked for.
    #[test]
    fn it_opens_the_join_or_the_tickets_page() {
        let join = "https://control.test/#join=ABCD-EFGH.SECRETSECRET";
        assert_eq!(asked(join), Ok(("https://control.test".to_owned(), true)));
        assert_eq!(opens(join, "https://control.test", true, "t1").as_str(), join);
        assert_eq!(asked("https://control.test"), Ok(("https://control.test".to_owned(), false)));
        assert_eq!(asked("http://127.0.0.1:9000/"), Ok(("http://127.0.0.1:9000".to_owned(), false)));
        assert_eq!(
            opens("https://control.test", "https://control.test", false, "t1").as_str(),
            "https://control.test/#app=t1"
        );
        for no in [
            "file:///etc/passwd",
            "javascript:alert(1)",
            "https://control.test/elsewhere",
            "https://control.test/#app=x",
            "nope",
        ] {
            assert!(asked(no).is_err(), "{no}");
        }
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

    /// The window's pages hear the ticket, after the app's own script.
    #[test]
    fn its_pages_hear_the_ticket() {
        let s = script("t1");
        assert!(s.contains("window.__arugulaApp = {"), "{s}");
        assert!(s.ends_with("window.__arugulaApp.signIn = { ticket: \"t1\" };"), "{s}");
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
