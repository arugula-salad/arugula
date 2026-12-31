//! When control doesn't answer (Arugula #2433): a signed-in window shows
//! this machine's own page in place of control's, says why, and goes back
//! once control answers.
//!
//! Signed in, a window's home is control's page (`home` in main.rs). While
//! control was down (Dec 30: its host unreachable for 45 minutes) that page
//! never loaded, and a webview says nothing of a page that didn't load:
//! WKWebView shows a blank window, and the app heard nothing. Every new
//! window, and the app opened again, went to the same page.
//!
//! So the app asks control itself (`answers`: `GET /control.json`), and a
//! refused or timed-out connection, or a 5xx, is down. `follow` asks while
//! the app runs, every `UP_EVERY` while control answers and every
//! `DOWN_EVERY` after a miss:
//!
//! - Down: windows on control's page or its platform page go to the
//!   daemon's page, and new ones open there (`home` asks `down`). The first
//!   look after a launch (or a join) moves them at once; once control has
//!   answered, `MISSES` in a row do, so one lost request moves nobody.
//! - The windows it sent there, and those opened there for it, are marked
//!   (`MARKED`), and their page carries a notice (`NOTICE`). A window the
//!   person sent there (*This machine*) isn't (`keep`).
//! - Back: the marked windows still on the daemon's page go to control's.

use std::{
    collections::BTreeSet,
    sync::{Mutex, OnceLock},
    time::{Duration, Instant},
};

use tauri::{AppHandle, Manager, WebviewWindow};

/// What the notice says: the words people see.
const SAYS: &str = "Can't reach Arugula's servers. This machine's panes and agents still work here, \
                    and the app goes back on its own once the servers answer.";

/// How often control is asked while it answers, and after a miss.
const UP_EVERY: Duration = Duration::from_secs(20);
const DOWN_EVERY: Duration = Duration::from_secs(5);
/// How long one ask may take.
const ASK_TIMEOUT: Duration = Duration::from_secs(5);
/// Misses in a row that make a control that answered down.
const MISSES: u32 = 2;
/// How often `follow` looks whether it's time to ask.
const TICK: Duration = Duration::from_secs(1);

#[derive(Clone, Copy, Debug, PartialEq)]
enum Reach {
    /// Not asked yet: home is control's page.
    Unknown,
    Up,
    Down,
}

/// What's known of one control.
struct Known {
    control: String,
    reach: Reach,
    /// Misses in a row.
    misses: u32,
}

static KNOWN: Mutex<Option<Known>> = Mutex::new(None);

/// Windows (labels) on the daemon's page because control was down.
static MARKED: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());

/// Whether `control` didn't answer when last asked: a window's home is the
/// daemon's page meanwhile.
pub fn down(control: &str) -> bool {
    KNOWN.lock().unwrap().as_ref().is_some_and(|k| k.control == control && k.reach == Reach::Down)
}

/// Whether the control the window may show is down.
fn down_now() -> bool {
    crate::cloud::control().is_some_and(|c| down(&c))
}

/// What a look at control makes of what was known: `answered` this time.
fn next(reach: Reach, misses: u32, answered: bool) -> (Reach, u32) {
    if answered {
        return (Reach::Up, 0);
    }
    let misses = misses + 1;
    match reach {
        Reach::Up if misses < MISSES => (Reach::Up, misses),
        _ => (Reach::Down, misses),
    }
}

/// Whether `control` answers: anything but a 5xx, within `ASK_TIMEOUT`.
fn answers(control: &str) -> bool {
    static A: OnceLock<ureq::Agent> = OnceLock::new();
    let agent = A.get_or_init(|| {
        ureq::Agent::config_builder().timeout_global(Some(ASK_TIMEOUT)).http_status_as_error(false).build().into()
    });
    match agent.get(&format!("{control}/control.json")).call() {
        Ok(r) => !r.status().is_server_error(),
        Err(_) => false,
    }
}

/// The control whose page is home now: joined, signed in, and not "Just
/// this machine".
fn watched(app: &AppHandle) -> Option<String> {
    let c = crate::cloud::control()?;
    (!crate::cloud::local_only(app, &c) && crate::cloud::signed_in(app, &c)).then_some(c)
}

/// Asks control while the app runs, and moves windows when it stops or
/// starts answering. For a thread of its own.
pub fn follow(app: AppHandle) {
    let mut due = Instant::now();
    loop {
        std::thread::sleep(TICK);
        let Some(c) = watched(&app) else {
            *KNOWN.lock().unwrap() = None;
            continue;
        };
        let (was, misses) = match &*KNOWN.lock().unwrap() {
            Some(k) if k.control == c => (k.reach, k.misses),
            _ => {
                due = Instant::now();
                (Reach::Unknown, 0)
            }
        };
        if Instant::now() < due {
            continue;
        }
        // No window to move: nothing to ask, until control stops
        // answering (a window that opens then goes to control's page).
        if was != Reach::Down && app.webview_windows().is_empty() {
            continue;
        }
        let (reach, misses) = next(was, misses, answers(&c));
        *KNOWN.lock().unwrap() = Some(Known { control: c.clone(), reach, misses });
        // A miss is asked about again soon, whether or not it moved anyone.
        due = Instant::now() + if misses == 0 { UP_EVERY } else { DOWN_EVERY };
        match (was, reach) {
            (Reach::Down, Reach::Up) => back(&app, &c),
            (_, Reach::Down) => away(&app, &c, was != Reach::Down),
            _ => {}
        }
    }
}

/// Windows on control's page or its platform page go to the daemon's page,
/// marked. While control stays down, one that went back there anyway (a
/// link) goes too.
fn away(app: &AppHandle, control: &str, first: bool) {
    let to = crate::page_at("/");
    // A WKWebView whose first page never loaded may say it shows nothing
    // (`about:blank`) rather than control's page: it goes too.
    let on_control = |u: &tauri::Url| crate::control_page(u) || crate::platform_page(u) || u.as_str() == "about:blank";
    let windows: Vec<WebviewWindow> =
        app.webview_windows().into_values().filter(|w| w.url().is_ok_and(|u| on_control(&u))).collect();
    if first || !windows.is_empty() {
        eprintln!("arugula: can't reach {control}: {} window(s) go to this machine's page", windows.len());
    }
    for w in windows {
        MARKED.lock().unwrap().insert(w.label().to_owned());
        let to = to.clone();
        let _ = app.run_on_main_thread(move || {
            let _ = w.navigate(to);
        });
    }
}

/// Control answers again: the marked windows still on the daemon's page go
/// back to control's.
fn back(app: &AppHandle, control: &str) {
    let marked = std::mem::take(&mut *MARKED.lock().unwrap());
    let to: tauri::Url = match format!("{control}/").parse() {
        Ok(u) => u,
        Err(_) => return,
    };
    let windows: Vec<WebviewWindow> = marked
        .iter()
        .filter_map(|l| app.get_webview_window(l))
        .filter(|w| w.url().is_ok_and(|u| crate::daemons(&u)))
        .collect();
    eprintln!("arugula: {control} answers again: {} window(s) go back to it", windows.len());
    for w in windows {
        let to = to.clone();
        let _ = app.run_on_main_thread(move || {
            let _ = w.navigate(to);
        });
    }
}

/// Window `label` opens on, or goes to, `url` as its home: marked when
/// that's the daemon's page because control is down.
pub fn went_home(label: &str, url: &tauri::Url) {
    if crate::daemons(url) && down_now() {
        MARKED.lock().unwrap().insert(label.to_owned());
    }
}

/// The person sent window `w` to the daemon's page (*This machine*): it
/// stays there, with no notice.
pub fn keep(w: &WebviewWindow) {
    if MARKED.lock().unwrap().remove(w.label()) {
        let _ = w.eval("document.getElementById('arugula-offline')?.remove()");
    }
}

/// Window `label` closed.
pub fn gone(label: &str) {
    MARKED.lock().unwrap().remove(label);
}

/// A page finished loading in `w`: the notice, on a marked window's
/// daemon's page.
pub fn loaded(w: &WebviewWindow, url: &tauri::Url) {
    if crate::daemons(url) && down_now() && MARKED.lock().unwrap().contains(w.label()) {
        let _ = w.eval(notice());
    }
}

/// The notice, at the foot of the page: once, and the person may close it.
/// Its style is set through the DOM, which a page's style-src doesn't stop.
const NOTICE: &str = r#"(() => {
  if (document.getElementById('arugula-offline')) return;
  const n = document.createElement('div');
  n.id = 'arugula-offline';
  n.setAttribute('role', 'status');
  Object.assign(n.style, {
    position: 'fixed', left: '50%', bottom: '44px', transform: 'translateX(-50%)', zIndex: '2147483647',
    display: 'flex', alignItems: 'center', gap: '10px', maxWidth: 'min(640px, calc(100vw - 32px))',
    padding: '8px 8px 8px 14px', borderRadius: '10px', background: '#1b2130', color: '#e6ebf4',
    border: '1px solid #3a4458', boxShadow: '0 6px 24px rgba(0,0,0,.45)',
    font: '13px/1.4 system-ui, -apple-system, sans-serif',
  });
  const dot = document.createElement('span');
  Object.assign(dot.style, { flex: 'none', width: '8px', height: '8px', borderRadius: '50%', background: '#e0a43a' });
  const text = document.createElement('span');
  text.textContent = __SAYS__;
  const close = document.createElement('button');
  close.type = 'button';
  close.textContent = '×';
  close.setAttribute('aria-label', 'Close');
  Object.assign(close.style, {
    flex: 'none', border: '0', background: 'transparent', color: '#7c8698', font: '18px/1 system-ui, sans-serif',
    cursor: 'pointer', padding: '2px 6px',
  });
  close.onclick = () => n.remove();
  n.append(dot, text, close);
  document.body.appendChild(n);
})();"#;

fn notice() -> String {
    NOTICE.replace("__SAYS__", &serde_json::to_string(SAYS).unwrap())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The first look acts at once; once control answered, it takes
    /// `MISSES` in a row; one answer brings it back.
    #[test]
    fn down_takes_misses_in_a_row_once_control_answered() {
        assert_eq!(next(Reach::Unknown, 0, false), (Reach::Down, 1), "a launch with control down");
        assert_eq!(next(Reach::Unknown, 0, true), (Reach::Up, 0));
        assert_eq!(next(Reach::Up, 0, false), (Reach::Up, 1), "one lost request moves nobody");
        assert_eq!(next(Reach::Up, 1, true), (Reach::Up, 0), "and an answer starts the count again");
        assert_eq!(next(Reach::Up, 1, false), (Reach::Down, 2));
        assert_eq!(next(Reach::Down, 2, false), (Reach::Down, 3));
        assert_eq!(next(Reach::Down, 3, true), (Reach::Up, 0));
    }

    /// Down is a refused connection or a 5xx; a 4xx is control answering
    /// (an older one with no `/control.json`).
    #[test]
    fn a_5xx_or_no_connection_is_down_and_a_4xx_answers() {
        use std::io::{Read, Write};
        let serve = |status: &'static str| {
            let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            let port = l.local_addr().unwrap().port();
            std::thread::spawn(move || {
                let (mut c, _) = l.accept().unwrap();
                let mut buf = [0u8; 1024];
                let _ = c.read(&mut buf);
                let _ = write!(c, "HTTP/1.1 {status}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
            });
            format!("http://127.0.0.1:{port}")
        };
        assert!(answers(&serve("200 OK")));
        assert!(answers(&serve("404 Not Found")));
        assert!(!answers(&serve("503 Service Unavailable")));
        assert!(!answers(&serve("502 Bad Gateway")));
        let closed = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        assert!(!answers(&format!("http://127.0.0.1:{closed}")), "refused");
    }

    #[test]
    fn the_notice_says_it_in_plain_words() {
        let n = notice();
        assert!(n.contains(r#"text.textContent = "Can't reach Arugula's servers."#), "{n}");
        assert!(!n.contains("__SAYS__"));
    }
}
