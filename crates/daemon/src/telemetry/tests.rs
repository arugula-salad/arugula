//! Telemetry against a fake endpoint: what reaches it, when, and signed or
//! not (M101's done-when).

use std::sync::atomic::AtomicU16;

use axum::{Router, extract::State, http::HeaderMap, routing::post};

use super::*;

/// What the fake endpoint got: each report, and its signature if any.
type Got = Arc<Mutex<Vec<(Report, Option<String>)>>>;
/// The status the fake answers a signed report with, then an unsigned one.
type Status = Arc<Mutex<(u16, u16)>>;

struct Rig {
    dir: PathBuf,
    got: Got,
    status: Status,
    url: String,
}

impl Drop for Rig {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

async fn rig(name: &str) -> Rig {
    let dir = std::env::temp_dir().join(format!("arugula-tel-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let got: Got = Default::default();
    let status = Arc::new(Mutex::new((200, 200)));
    let app = Router::new()
        .route(
            TELEMETRY,
            post(|State((got, status)): State<(Got, Status)>, headers: HeaderMap, body: String| async move {
                let sig = headers.get(crate::control::AUTH).map(|v| v.to_str().unwrap().to_owned());
                let (signed, unsigned) = *status.lock().unwrap();
                let code = if sig.is_some() { signed } else { unsigned };
                if code == 200 {
                    got.lock().unwrap().push((serde_json::from_str(&body).unwrap(), sig));
                }
                axum::http::StatusCode::from_u16(code).unwrap()
            }),
        )
        .with_state((got.clone(), status.clone()));
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", l.local_addr().unwrap());
    crate::task::spawn(axum::serve(l, app).into_future());
    Rig { dir, got, status, url }
}

/// No waiting for `started`, and no retry delay.
const FAST: Timing = Timing {
    started_after: Duration::ZERO,
    tick: Duration::from_secs(3600),
    day: Duration::from_secs(24 * 3600),
    retry: Duration::ZERO,
};

impl Rig {
    /// A daemon's telemetry here, with `env` and reports to the fake.
    fn telemetry(&self, env: &[(&'static str, &'static str)], timing: Timing) -> Arc<Telemetry> {
        let url = self.url.clone();
        let env: Vec<_> = env.to_vec();
        let env: Env = Arc::new(move |k: &str| {
            if k == consent::URL_ENV {
                return Some(url.clone());
            }
            env.iter().find(|(n, _)| *n == k).map(|(_, v)| v.to_string())
        });
        Telemetry::new(&self.dir, env, timing, Channel::Source)
    }

    fn events(&self) -> Vec<Event> {
        self.got.lock().unwrap().iter().flat_map(|(r, _)| r.events.clone()).collect()
    }

    fn yes(&self) {
        consent::set(&self.dir, true, "cli", now_ms()).unwrap();
    }
}

#[tokio::test]
async fn with_no_file_nothing_is_ever_sent() {
    let r = rig("none").await;
    let t = r.telemetry(&[], FAST);
    t.count(|c| c.panes_opened += 1);
    for _ in 0..3 {
        t.look().await;
    }
    t.save();
    assert!(r.got.lock().unwrap().is_empty());
    assert!(!r.dir.join(COUNTS_FILE).exists(), "nothing counted, nothing kept");
}

/// Before a yes, "what's sent" is this machine's first report, marked as a
/// preview: its own version and platform, no counts, no install id.
#[tokio::test]
async fn the_preview_shows_what_a_yes_would_send() {
    let r = rig("preview").await;
    let t = r.telemetry(&[], FAST);
    let p = t.info().preview.expect("a preview while not asked");
    assert_eq!(p["preview_only"], true);
    assert_eq!(p["install"], PREVIEW_INSTALL);
    assert_eq!(p["version"], arugula_core::version::get());
    assert_eq!((p["channel"].as_str(), p["control"].as_str()), (Some("source"), Some("none")));
    let report: Report = serde_json::from_value(p).unwrap();
    assert!(report.check().is_err(), "a preview can't be taken for a report");
    let names: Vec<_> = report.events.iter().map(|e| serde_json::to_value(e).unwrap()["event"].clone()).collect();
    assert_eq!(names, ["opted-in", "started", "daily"]);
    assert_eq!(report.events[2], Event::Daily(Counts::default()), "nothing is counted before a yes");

    r.yes();
    let p = t.info().preview.unwrap();
    assert!(p.get("preview_only").is_none(), "on, it's the real next report");
    assert_eq!(p["install"].as_str(), consent::read(&r.dir).unwrap().install.as_deref());
}

#[tokio::test]
async fn after_a_yes_opted_in_then_started_arrive() {
    let r = rig("yes").await;
    // Long enough that a loaded machine looks before it's due.
    let t = r.telemetry(&[], Timing { started_after: Duration::from_millis(1500), ..FAST });
    r.yes();
    t.answered();
    t.look().await;
    assert_eq!(r.events(), [Event::OptedIn { via: Surface::Cli }], "opted-in at once");
    for _ in 0..100 {
        tokio::time::sleep(Duration::from_millis(100)).await;
        t.look().await;
        if r.events().len() > 1 {
            break;
        }
    }
    assert_eq!(r.events(), [Event::OptedIn { via: Surface::Cli }, Event::Started { service: false }]);
    let report = r.got.lock().unwrap()[0].0.clone();
    assert_eq!(Some(report.install.as_str()), consent::read(&r.dir).unwrap().install.as_deref());
    assert_eq!((report.channel, report.control), (Channel::Source, ControlKind::None));
    assert!(report.check().is_ok());
    t.look().await;
    assert_eq!(r.events().len(), 2, "each once");
}

/// What's counted between a yes and the look it wakes is the day's, and
/// shown at once (#2429: a note right after a yes was lost to that look).
#[tokio::test]
async fn a_count_right_after_a_yes_is_kept() {
    let r = rig("yes-count").await;
    let t = r.telemetry(&[], Timing { started_after: Duration::from_secs(3600), ..FAST });
    r.yes();
    t.answered();
    t.count(|c| c.web_errors += 1);
    let daily = |t: &Telemetry| {
        let p = t.info().preview.unwrap();
        p["events"].as_array().unwrap().iter().find(|e| e["event"] == "daily").unwrap()["web_errors"].clone()
    };
    assert_eq!(daily(&t), 1, "shown before any look");
    t.look().await;
    assert_eq!(r.events(), [Event::OptedIn { via: Surface::Cli }]);
    assert_eq!(daily(&t), 1, "and kept by it");
}

/// Keeping what a yes's first look finds never reaches back before the
/// yes: what came while off was counted nowhere, so it isn't shown or sent.
#[tokio::test]
async fn a_count_before_a_yes_stays_uncounted() {
    let r = rig("before-yes").await;
    let t = r.telemetry(&[], Timing { started_after: Duration::from_secs(3600), ..FAST });
    t.count(|c| c.web_errors += 1);
    let n = TelemetryNoteRequest { views: [("chat".into(), 3)].into(), web_errors: 2 };
    t.count(|c| add_note(c, &n));
    t.look().await;
    t.count(|c| c.web_errors += 1);
    r.yes();
    t.answered();
    let daily = |t: &Telemetry| {
        let p = t.info().preview.unwrap();
        p["events"].as_array().unwrap().iter().find(|e| e["event"] == "daily").unwrap().clone()
    };
    assert_eq!(
        (daily(&t)["web_errors"].clone(), daily(&t)["views"].clone()),
        (serde_json::json!(0), serde_json::json!({}))
    );
    t.look().await;
    t.live.lock().unwrap().kept.since = 0;
    t.look().await;
    let sent = r.events().into_iter().find_map(|e| if let Event::Daily(c) = e { Some(c) } else { None });
    let sent = sent.expect("a day's counts");
    assert_eq!((sent.web_errors, sent.views.len()), (0, 0), "nothing from before the yes is sent");
}

#[tokio::test]
async fn do_not_track_sends_nothing_even_with_a_yes() {
    let r = rig("dnt").await;
    r.yes();
    for env in [("DO_NOT_TRACK", "1"), (consent::ENV, "off"), ("CI", "true")] {
        let t = r.telemetry(&[env], FAST);
        t.count(|c| c.panes_opened += 1);
        t.look().await;
        assert!(!t.info().on, "{env:?}");
    }
    assert!(r.got.lock().unwrap().is_empty());
}

#[tokio::test]
async fn off_deletes_the_install_id_and_the_queue() {
    let r = rig("off").await;
    *r.status.lock().unwrap() = (503, 503);
    r.yes();
    let t = r.telemetry(&[], FAST);
    t.count(|c| c.panes_opened += 1);
    t.look().await;
    t.save();
    let kept: Kept = serde_json::from_slice(&std::fs::read(r.dir.join(COUNTS_FILE)).unwrap()).unwrap();
    assert_eq!(kept.queue.len(), 2, "kept to try again: {kept:?}");

    consent::set(&r.dir, false, "cli", now_ms()).unwrap();
    t.answered();
    assert_eq!(consent::read(&r.dir).unwrap().install, None);
    assert!(!r.dir.join(COUNTS_FILE).exists());
    *r.status.lock().unwrap() = (200, 200);
    t.count(|c| c.panes_opened += 1);
    t.look().await;
    t.save();
    assert!(r.got.lock().unwrap().is_empty(), "the queue went with the no");
    assert!(!r.dir.join(COUNTS_FILE).exists(), "and nothing is counted after it");
}

#[tokio::test]
async fn a_failed_report_is_tried_again_and_a_week_old_one_dropped() {
    let r = rig("retry").await;
    *r.status.lock().unwrap() = (429, 429);
    r.yes();
    let t = r.telemetry(&[], Timing { retry: Duration::from_secs(3600), ..FAST });
    t.look().await;
    *r.status.lock().unwrap() = (200, 200);
    t.look().await;
    assert!(r.got.lock().unwrap().is_empty(), "not again before the next try");
    t.live.lock().unwrap().wait_until = None;
    t.look().await;
    assert_eq!(r.events().len(), 2, "sent at the next try");

    *r.status.lock().unwrap() = (503, 503);
    t.live
        .lock()
        .unwrap()
        .kept
        .queue
        .push(Queued { at: now_ms() - WEEK_MS - 1, event: Event::Started { service: true } });
    t.live.lock().unwrap().wait_until = None;
    t.look().await;
    assert!(t.live.lock().unwrap().kept.queue.is_empty(), "a week old is dropped");
}

#[tokio::test]
async fn a_joined_daemons_report_is_signed_and_an_unjoined_ones_isnt() {
    static N: AtomicU16 = AtomicU16::new(0);
    let r = rig("signed").await;
    r.yes();
    let n = N.fetch_add(1, Ordering::Relaxed);
    let at = |url: &str| {
        let d = r.dir.join(format!("control-{n}-{}", url.len()));
        std::fs::create_dir_all(&d).unwrap();
        crate::control::tests::joined_at(&d, url)
    };
    let sig = |t: &Arc<Telemetry>| {
        let r = &r;
        let t = t.clone();
        async move {
            r.got.lock().unwrap().clear();
            t.look().await;
            r.got.lock().unwrap().pop().map(|(rep, sig)| (rep.control, sig.is_some()))
        }
    };

    let joined = r.telemetry(&[], FAST);
    let _ = joined.signer.set(at(&r.url));
    assert!(joined.info().signed);
    assert_eq!(sig(&joined).await, Some((ControlKind::SelfHosted, true)), "joined to the control it sends to");

    let elsewhere = r.telemetry(&[], FAST);
    let _ = elsewhere.signer.set(at("https://someone-elses.example"));
    elsewhere.live.lock().unwrap().kept = Kept::default();
    assert_eq!(sig(&elsewhere).await, Some((ControlKind::SelfHosted, false)), "someone else's control isn't signed to");

    let alone = r.telemetry(&[], FAST);
    assert_eq!(sig(&alone).await, Some((ControlKind::None, false)));

    // A stale enrolment: control refuses its signature, so it goes again
    // unsigned, and stays unsigned.
    *r.status.lock().unwrap() = (401, 200);
    let stale = r.telemetry(&[], FAST);
    let _ = stale.signer.set(at(&r.url));
    assert_eq!(sig(&stale).await, Some((ControlKind::SelfHosted, false)));
    stale.live.lock().unwrap().kept.queue.push(Queued { at: now_ms(), event: Event::Started { service: false } });
    assert_eq!(sig(&stale).await, Some((ControlKind::SelfHosted, false)), "no signed try first");
}

#[tokio::test]
async fn counts_survive_a_restart() {
    let r = rig("restart").await;
    r.yes();
    let t = r.telemetry(&[], FAST);
    t.look().await;
    t.count(|c| c.panes_opened += 2);
    t.save();
    drop(t);

    let after = r.telemetry(&[], FAST);
    let kept = after.live.lock().unwrap().kept.clone();
    assert_eq!(kept.counts.panes_opened, 2);
    after.count(|c| *c.blocks_opened.entry(BlockKind::Browser).or_default() += 1);
    after.live.lock().unwrap().kept.since = 0;
    after.look().await;
    let daily = r.events().into_iter().find_map(|e| if let Event::Daily(c) = e { Some(c) } else { None });
    let daily = daily.expect("a day's counts");
    assert_eq!(daily.panes_opened, 2);
    assert_eq!(daily.blocks_opened[&BlockKind::Browser], 1);
    assert_eq!(r.events().iter().filter(|e| matches!(e, Event::OptedIn { .. })).count(), 1, "the same install");
}

#[test]
fn what_it_names() {
    assert_eq!(runtime("claude", &[]), AgentRuntime::Claude);
    assert_eq!(runtime("managoat", &[]), AgentRuntime::Cloud);
    assert_eq!(runtime("acp", &["/usr/bin/gemini".into(), "--acp".into()]), AgentRuntime::Gemini);
    assert_eq!(runtime("acp", &["my-agent".into()]), AgentRuntime::Other);
    assert_eq!(block_kind(BlockType::Forge, &serde_json::json!({ "kind": "issue" })), BlockKind::Issue);
    assert_eq!(block_kind(BlockType::Diff, &Value::Null), BlockKind::Review);
    assert_eq!(block_kind(BlockType::Agent, &serde_json::json!({ "import": "x" })), BlockKind::Conversation);
    // What each type is counted as, byte for byte, as before KINDS (#1794):
    // dashboards key on these.
    let named = |t: BlockType, config: Value| serde_json::to_value(block_kind(t, &config)).unwrap();
    let pinned = [
        (BlockType::Terminal, "terminal"),
        (BlockType::Browser, "browser"),
        (BlockType::Agent, "agent"),
        (BlockType::Editor, "editor"),
        (BlockType::Diff, "review"),
        (BlockType::File, "files"),
        (BlockType::Remote, "other"),
        (BlockType::Workspace, "workspace"),
        (BlockType::App, "studio"),
        (BlockType::Forge, "pr"),
        (BlockType::Invite, "other"),
        (BlockType::Agents, "other"),
        (BlockType::Doc, "other"),
        (BlockType::Chat, "chat"),
        (BlockType::TeamChat, "other"),
        (BlockType::Board, "other"),
        (BlockType::Embed, "other"),
        (BlockType::Unknown, "other"),
    ];
    assert_eq!(pinned.len(), arugula_proto::block_kind::KINDS.len() + 1, "pin the new type's telemetry here");
    for (t, want) in pinned {
        assert_eq!(named(t, Value::Null), want, "{t:?}");
    }
    assert_eq!(named(BlockType::Agent, serde_json::json!({ "import": "x" })), "conversation");
    assert_eq!(named(BlockType::Forge, serde_json::json!({ "kind": "issue" })), "issue");
    // Each KINDS row's word is one telemetry knows: a typo isn't "other".
    for k in arugula_proto::block_kind::KINDS {
        let named = block_kind(k.kind, &Value::Null);
        assert_eq!(named == BlockKind::Other, k.telemetry == "other", "{:?}'s telemetry {}", k.kind, k.telemetry);
    }
    let home = Path::new("/home/me");
    assert_eq!(channel(Path::new("/home/me/.local/bin/arugulad"), home), Channel::Script);
    assert_eq!(channel(Path::new("/opt/homebrew/Cellar/arugula/0.42.0/bin/arugulad"), home), Channel::Homebrew);
    assert_eq!(channel(Path::new("/Applications/Arugula.app/Contents/MacOS/arugulad"), home), Channel::Desktop);
    assert_eq!(channel(Path::new("/home/me/src/arugula/target/release/arugulad"), home), Channel::Source);
    assert_eq!(channel(Path::new("/usr/bin/arugulad"), home), Channel::Other);
    assert!(!Telemetry::from_env(Path::new("/nonexistent"), home).info().on, "a test build's is off");
}

/// A crash as the panic hook writes it (`arugula_proto`'s twin of the wire
/// type), `at` ms.
fn crash_at(dir: &Path, at: u64) -> PathBuf {
    let c = crash::Crash {
        process: crash::Process::Daemon,
        version: "0.42.0".into(),
        location: "crates/daemon/src/main.rs:12".into(),
        frames: vec!["arugulad::main".into()],
        at,
    };
    crash::write(dir, &c).unwrap()
}

/// The hook's file is the wire's `Crash`, and keeps the wire's limits.
#[test]
fn a_crash_file_is_the_wires_crash() {
    use arugula_control_wire::telemetry::{MAX_FRAMES, Process};
    assert_eq!(crash::MAX_FRAMES, MAX_FRAMES);
    for (p, w) in [
        (crash::Process::Daemon, Process::Daemon),
        (crash::Process::Cli, Process::Cli),
        (crash::Process::Desktop, Process::Desktop),
    ] {
        let c = crash::Crash {
            process: p,
            version: "0.42.0".into(),
            location: crash::UNKNOWN.into(),
            frames: vec![],
            at: 3,
        };
        let wire: Crash = serde_json::from_value(serde_json::to_value(&c).unwrap()).unwrap();
        assert_eq!(wire.process, w);
        assert!(takes(&wire), "{wire:?}");
    }
}

#[tokio::test]
async fn a_crash_goes_with_the_next_report_and_its_file_once_taken() {
    let r = rig("crash").await;
    r.yes();
    let now = now_ms();
    let first = crash_at(&r.dir, now - 10);
    *r.status.lock().unwrap() = (503, 503);
    let t = r.telemetry(&[], FAST);
    t.look().await;
    assert!(first.exists(), "not taken: kept");
    assert_eq!(t.info().preview.unwrap()["crashes"][0]["location"], "crates/daemon/src/main.rs:12", "and shown");

    *r.status.lock().unwrap() = (200, 200);
    t.live.lock().unwrap().wait_until = None;
    t.look().await;
    let got = r.got.lock().unwrap().clone();
    assert_eq!(got.len(), 1);
    let c = &got[0].0.crashes;
    assert_eq!(c.len(), 1);
    assert_eq!(
        (c[0].process, c[0].location.as_str(), c[0].frames.as_slice(), c[0].at),
        (
            arugula_control_wire::telemetry::Process::Daemon,
            "crates/daemon/src/main.rs:12",
            &["arugulad::main".to_owned()][..],
            now - 10
        )
    );
    assert!(!first.exists(), "deleted once taken");

    // A report's worth at a time, the oldest first; the rest wait for the
    // next report that goes.
    let files: Vec<_> = (0..MAX_CRASHES as u64 + 2).map(|i| crash_at(&r.dir, now + i)).collect();
    t.look().await;
    assert_eq!(r.got.lock().unwrap().len(), 1, "crashes alone don't make a report");
    t.live.lock().unwrap().kept.queue.push(Queued { at: now_ms(), event: Event::Started { service: false } });
    t.look().await;
    assert_eq!(r.got.lock().unwrap()[1].0.crashes.len(), MAX_CRASHES);
    assert!(files[..MAX_CRASHES].iter().all(|f| !f.exists()));
    assert!(files[MAX_CRASHES..].iter().all(|f| f.exists()));

    // A week old, or one control wouldn't take, is dropped.
    let old = crash_at(&r.dir, now - WEEK_MS - 1);
    let bad = r.dir.join(crash::DIR).join(format!("{}-cli.json", now + 100));
    std::fs::write(&bad, r#"{"process":"cli","version":"0.42.0","location":"/home/x/y.rs:1","frames":[],"at":1}"#)
        .unwrap();
    t.live.lock().unwrap().kept.queue.push(Queued { at: now_ms(), event: Event::Started { service: false } });
    t.look().await;
    assert_eq!(r.got.lock().unwrap()[2].0.crashes.len(), 2);
    assert!(!old.exists() && !bad.exists());
    assert!(crash::list(&r.dir).is_empty());
}

#[tokio::test]
async fn a_no_empties_crashes() {
    let r = rig("crash-no").await;
    r.yes();
    crash_at(&r.dir, now_ms());
    // Kept while it's off for another reason.
    let dnt = r.telemetry(&[("DO_NOT_TRACK", "1")], FAST);
    dnt.look().await;
    assert_eq!(crash::list(&r.dir).len(), 1);
    // A no by hand in the file, which the daemon follows.
    std::fs::write(r.dir.join(consent::FILE), r#"{"telemetry": false, "asked": 1}"#).unwrap();
    r.telemetry(&[], FAST).look().await;
    assert!(crash::list(&r.dir).is_empty());
    assert!(r.got.lock().unwrap().is_empty());
}

/// The web client's notes (M103): views by name, an unknown one as
/// `other`, and every count capped, however a page asks.
#[test]
fn a_note_adds_views_and_caps_them() {
    let note = |views: &[(&str, u32)], web_errors: u32| TelemetryNoteRequest {
        views: views.iter().map(|(k, v)| (k.to_string(), *v)).collect(),
        web_errors,
    };
    let mut c = Counts::default();
    add_note(&mut c, &note(&[("swarm", 2), ("getting-started", 1), ("nonsense", 3), ("more-nonsense", 4)], 1));
    add_note(&mut c, &note(&[("swarm", 1)], 0));
    assert_eq!(c.views.get(&View::Swarm), Some(&3));
    assert_eq!(c.views.get(&View::GettingStarted), Some(&1));
    assert_eq!(c.views.get(&View::Other), Some(&7));
    assert_eq!(c.web_errors, 1);

    // One note adds at most NOTE_MAX to a count, however many names fold
    // into it; a day's count stops at DAY_MAX.
    let mut c = Counts::default();
    add_note(&mut c, &note(&[("chat", u32::MAX), ("x", NOTE_MAX), ("y", NOTE_MAX)], u32::MAX));
    assert_eq!((c.views[&View::Chat], c.views[&View::Other], c.web_errors), (NOTE_MAX, NOTE_MAX, NOTE_MAX));
    for _ in 0..(DAY_MAX / NOTE_MAX + 5) {
        add_note(&mut c, &note(&[("chat", NOTE_MAX)], NOTE_MAX));
    }
    assert_eq!((c.views[&View::Chat], c.web_errors), (DAY_MAX, DAY_MAX));
}

#[test]
fn the_apps_window_counts_as_desktop() {
    let mut h = HeaderMap::new();
    h.insert(axum::http::header::USER_AGENT, "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/605.1.15".parse().unwrap());
    assert_eq!(surface_of(&h, None), Surface::Web);
    assert_eq!(surface_of(&h, Some("via=desktop")), Surface::Desktop);
    h.insert(axum::http::header::USER_AGENT, "Mozilla/5.0 (iPhone; CPU iPhone OS 18_0) Mobile".parse().unwrap());
    assert_eq!(surface_of(&h, None), Surface::Phone);
}
