//! A read-only link to a session (`POST /api/links`), through to its end:
//! the owner lists and revokes it, its viewer's channel closes at once and
//! won't reopen, control hears there's nothing left to let through, and
//! nobody but the owner can do any of it.

// Over the daemon's Unix socket; Windows gets its named pipe in M56 (#219).
#![cfg(unix)]

use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    time::Duration,
};

use arugula_e2e::{
    Cert, DeviceKeys, Kind,
    channel::{Channel, Initiator, Msg, Refusal, RequestHead, Welcome, prologue},
};
use arugula_testkit::{Daemon, arugulad};
use axum::{
    Json, Router,
    extract::State,
    routing::{get, post},
};
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio_tungstenite::tungstenite::Message;

type Ws = tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

/// Every access list the machine told control, in order.
type Told = Arc<Mutex<Vec<Value>>>;

/// A control that trusts this device (the account's root) and this daemon,
/// keeps the access lists it's told and counts the machine's refreshes.
/// While `stall` is set it doesn't answer an access list.
async fn fake_control(certs: Vec<Cert>, told: Told, refreshes: Arc<AtomicUsize>, stall: Arc<AtomicBool>) -> String {
    let trust = json!({ "certs": certs, "revocations": [] });
    let trust = move || async move {
        refreshes.fetch_add(1, Ordering::SeqCst);
        Json(trust)
    };
    let info = json!({ "control": true, "daemon_auth": 2 });
    let access = post(move |State(told): State<Told>, Json(b): Json<Value>| async move {
        if stall.load(Ordering::SeqCst) {
            tokio::time::sleep(Duration::from_secs(30)).await;
        }
        told.lock().unwrap().push(b);
        Json(json!({}))
    });
    let app = Router::new()
        .route("/control.json", get(move || async move { Json(info) }))
        .route("/api/daemon/trust", get(trust))
        .route("/api/daemon/peers", get(|| async { Json(json!({})) }))
        .route("/api/daemon/push-subs", get(|| async { Json(json!({ "subs": [] })) }))
        .route("/api/daemon/access", access)
        .with_state(told);
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let at = format!("http://{}", l.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(l, app).await.unwrap() });
    at
}

struct Rig {
    d: Daemon,
    daemon: DeviceKeys,
    told: Told,
    refreshes: Arc<AtomicUsize>,
    stall: Arc<AtomicBool>,
}

/// A machine joined to control, with a session, started with `args` too.
async fn rig(args: &[&str]) -> Rig {
    rig_joined(args, false).await
}

/// [`rig`]; `by_control`: joined on control's word, as a machine joins
/// now, so no device certificate is anywhere on it.
async fn rig_joined(args: &[&str], by_control: bool) -> Rig {
    let device = DeviceKeys::generate();
    let mut root = Cert::new(&device, "a1", Kind::Browser, "laptop");
    root.sign_with(&device);
    let mut d = arugulad!("links")
        .no_provider()
        .no_tailscale()
        .args(["--direct-url", "http://127.0.0.1:0"])
        .args(args)
        .wait_secs(30)
        .start();
    let daemon = DeviceKeys::load_or_create(&d.state.join("daemon.key")).unwrap();
    let mut cert = Cert::new(&daemon, "a1", Kind::Daemon, "test");
    cert.sign_with(&device);
    let certs = vec![root, cert.clone()];
    let told = Told::default();
    let refreshes = Arc::new(AtomicUsize::new(0));
    let stall = Arc::new(AtomicBool::new(false));
    let control = fake_control(certs.clone(), told.clone(), refreshes.clone(), stall.clone()).await;
    let saved = if by_control {
        json!({ "url": control, "by_control": { "at": 1 }, "cert": cert, "login": "me" })
    } else {
        json!({
            "url": control,
            "trust": { "account": "a1", "root": device.id() },
            "cert": cert,
            "certs": certs,
            "login": "me",
        })
    };
    std::fs::write(d.state.join("control.json"), saved.to_string()).unwrap();
    d.stop();
    d.start();
    d.wait_for("joined", || d.get("/api/host")["control_state"]["state"] == "joined");
    d.wait_for("a session", || d.get("/api/panes")[0]["session"].is_u64());
    Rig { d, daemon, told, refreshes, stall }
}

fn session(d: &Daemon) -> u64 {
    d.get("/api/panes")[0]["session"].as_u64().unwrap()
}

/// A link to `session` with `key`'s public half: its id, as the list has it.
fn mint(d: &Daemon, session: u64, key: &DeviceKeys) -> String {
    let made =
        d.post("/api/links", json!({ "session": session, "key": hex::encode(key.noise_public), "ttl_secs": 3600 }));
    made["link"].as_str().unwrap().strip_prefix("link:").unwrap().to_owned()
}

/// A channel at `/e2e` with this link's key: the socket, the channel, and
/// what message 2 said.
async fn open(r: &Rig, key: &DeviceKeys) -> (Ws, Channel, Vec<u8>) {
    let (mut ws, _) = tokio_tungstenite::connect_async(format!("ws://127.0.0.1:{}/e2e", r.d.port)).await.unwrap();
    let (init, m1) = Initiator::start_with(key, &r.daemon.noise_public, &prologue(&r.daemon.id()), &[]).unwrap();
    ws.send(Message::Binary(m1.into())).await.unwrap();
    let m2 = loop {
        match tokio::time::timeout(Duration::from_secs(10), ws.next()).await.expect("message 2") {
            Some(Ok(Message::Binary(b))) => break b,
            Some(Ok(_)) => continue,
            other => panic!("hung up instead of answering: {other:?}"),
        }
    };
    let (said, ch) = init.finish(&m2).unwrap();
    (ws, ch, said)
}

/// The next whole message, or `None` once the channel closed.
async fn next(ws: &mut Ws, ch: &Channel) -> Option<Msg> {
    loop {
        let m = tokio::time::timeout(Duration::from_secs(10), ws.next()).await.expect("the channel stays quiet");
        let Some(Ok(Message::Binary(w))) = m else { return None };
        if let Some(m) = ch.open(&w).unwrap() {
            return Some(m);
        }
    }
}

/// One request over the channel: its status.
async fn ask(ws: &mut Ws, ch: &Channel, id: u32, method: &str, path: &str) -> u16 {
    let head = RequestHead {
        method: method.into(),
        path: path.into(),
        content_type: None,
        stream: false,
        headers: Default::default(),
    };
    for w in ch.seal(&Msg::Request { id, head, body: vec![] }).unwrap() {
        ws.send(Message::Binary(w.into())).await.unwrap();
    }
    loop {
        match next(ws, ch).await.expect("an answer") {
            Msg::Response { id: got, head, .. } if got == id => return head.status,
            _ => continue,
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn revoking_a_link_removes_it_and_closes_its_channel_at_once() {
    let r = rig(&[]).await;
    let s = session(&r.d);
    let (key, other) = (DeviceKeys::generate(), DeviceKeys::generate());
    let id = mint(&r.d, s, &key);

    // Listed for its session, with nothing that would open it.
    let listed = r.d.get(&format!("/api/links?session={s}"));
    assert_eq!(listed.as_array().unwrap().len(), 1, "{listed}");
    assert_eq!(listed[0]["id"], id.as_str());
    assert_eq!(listed[0]["session"], s);
    assert!(listed[0]["expires_ms"].as_u64().unwrap() > listed[0]["made_ms"].as_u64().unwrap());
    assert!(listed[0].get("key").is_none(), "{listed}");
    assert!(!listed.to_string().contains(&hex::encode(key.noise_public)), "{listed}");
    assert_eq!(r.d.get(&format!("/api/links?session={}", s + 1000)), json!([]));
    assert_eq!(r.d.get("/api/links").as_array().unwrap().len(), 1);
    // The ACL's route doesn't take a link: this is what ends one.
    let (status, why) =
        r.d.raw("POST", "/api/acl", Some(json!({ "session": s, "principal": format!("link:{id}"), "role": null })));
    assert_eq!(status, 400, "{why}");
    assert!(why.contains("arugula links revoke"), "{why}");

    // A live viewer, who can't do any of this themselves.
    let (mut ws, ch, said) = open(&r, &key).await;
    assert!(Welcome::decode(&said).is_some(), "welcomed");
    assert_eq!(ask(&mut ws, &ch, 1, "GET", "/api/links").await, 403);
    assert_eq!(ask(&mut ws, &ch, 2, "DELETE", &format!("/api/links/{id}")).await, 403);
    assert_eq!(r.d.get("/api/links").as_array().unwrap().len(), 1);

    // Control knows there's a link to let viewers through to.
    r.d.wait_for("control told of the link", || {
        r.told.lock().unwrap().last().is_some_and(|b| b["links_until"].is_u64())
    });

    // Another link stays when this one goes; so does control's word.
    let other_id = mint(&r.d, s, &other);
    let (mut other_ws, other_ch, _) = open(&r, &other).await;

    let before = std::time::Instant::now();
    assert_eq!(r.d.raw("DELETE", &format!("/api/links/{id}"), None).0, 200);
    let mut told_why = false;
    while let Some(m) = next(&mut ws, &ch).await {
        if let Msg::Text(t) = m {
            told_why |= t.contains("your access was removed");
        }
    }
    assert!(before.elapsed() < Duration::from_secs(5), "closed in {:?}", before.elapsed());
    assert!(told_why, "the viewer hears why");
    let grants = r.d.get("/api/acl")["grants"].clone();
    assert!(grants.as_array().unwrap().iter().all(|g| g["principal"] != format!("link:{id}").as_str()), "{grants}");
    let listed = r.d.get("/api/links");
    assert_eq!(listed.as_array().unwrap().len(), 1, "{listed}");
    assert_eq!(listed[0]["id"], other_id.as_str());
    assert_eq!(ask(&mut other_ws, &other_ch, 1, "GET", "/api/host").await, 200, "the other link's viewer stays");

    // It won't reopen, and it's gone only once.
    let (_ws, _, said) = open(&r, &key).await;
    assert_eq!(Refusal::decode(&said), Some(Refusal::unknown_device()));
    assert_eq!(r.d.raw("DELETE", &format!("/api/links/{id}"), None).0, 404);

    // With the last one gone, control hears there's nothing to let through.
    assert_eq!(r.d.raw("DELETE", &format!("/api/links/{other_id}"), None).0, 200);
    while next(&mut other_ws, &other_ch).await.is_some() {}
    r.d.wait_for("control told there's nothing left", || {
        r.told.lock().unwrap().last().is_some_and(|b| b["links_until"].is_null())
    });
    assert_eq!(r.d.get("/api/links"), json!([]));

    // The log says so.
    let audit = r.d.get("/api/acl")["audit"].clone();
    let lines: Vec<&str> = audit
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["principal"] == format!("link:{id}").as_str())
        .map(|e| e["action"].as_str().unwrap())
        .collect();
    assert_eq!(lines, ["link", "revoke"]);
}

/// A session closing takes its links with it: their viewers are hung up on
/// at once, and control hears there's nothing left to let through. With no
/// relay, the machine looks at control only every ten seconds unless told
/// to, so neither waits for that.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn closing_a_session_ends_its_links_viewers_at_once() {
    let r = rig(&["--no-relay"]).await;
    let pane = r.d.post("/api/run", json!({ "command": "sleep 600", "session": "shown" }))["pane"].as_u64().unwrap();
    let panes = r.d.get("/api/panes");
    let s = panes.as_array().unwrap().iter().find(|p| p["id"] == pane).unwrap()["session"].as_u64().unwrap();
    let key = DeviceKeys::generate();
    let id = mint(&r.d, s, &key);
    let (mut ws, ch, said) = open(&r, &key).await;
    assert!(Welcome::decode(&said).is_some(), "welcomed");
    r.d.wait_for("control told of the link", || {
        r.told.lock().unwrap().last().is_some_and(|b| b["links_until"].is_u64())
    });
    // Just after a look at control, so the next on its own is far off.
    let seen = r.refreshes.load(Ordering::SeqCst);
    r.d.wait_for("a refresh", || r.refreshes.load(Ordering::SeqCst) > seen);

    let (before, refreshed) = (std::time::Instant::now(), r.refreshes.load(Ordering::SeqCst));
    r.d.post(&format!("/api/panes/{pane}/close"), json!({}));
    let mut told_why = false;
    while let Some(m) = next(&mut ws, &ch).await {
        if let Msg::Text(t) = m {
            told_why |= t.contains("your access was removed");
        }
    }
    assert_eq!(r.refreshes.load(Ordering::SeqCst), refreshed, "closed by the machine, not a look at control");
    assert!(told_why, "the viewer hears why");
    r.d.wait_for("control told there's nothing left", || {
        r.told.lock().unwrap().last().is_some_and(|b| b["links_until"].is_null())
    });
    assert!(before.elapsed() < Duration::from_secs(5), "control told in {:?}", before.elapsed());
    assert_eq!(r.d.get("/api/links"), json!([]));
    let (_ws, _, said) = open(&r, &key).await;
    assert_eq!(Refusal::decode(&said), Some(Refusal::unknown_device()), "link:{id} won't reopen");
}

/// Sharing a session tells control before the call answers, so the person
/// let in sees the machine at once rather than at their page's next look
/// (https://app.arugula.io/issues/iss_95da03e1067fa2c47b9e06d14b6aabd3).
/// A control that doesn't answer holds the call only about 2 s, and the
/// share stands.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn sharing_tells_control_before_it_answers() {
    let r = rig(&["--no-relay"]).await;
    let s = session(&r.d);
    let told_of = |who: &str| {
        r.told.lock().unwrap().last().is_some_and(|b| b["accounts"].as_array().unwrap().iter().any(|a| a == who))
    };
    // Just after a look at control, so the next on its own is far off.
    let seen = r.refreshes.load(Ordering::SeqCst);
    r.d.wait_for("a refresh", || r.refreshes.load(Ordering::SeqCst) > seen);

    let before = std::time::Instant::now();
    r.d.post("/api/acl", json!({ "session": s, "principal": "account:b1", "role": "viewer" }));
    assert!(told_of("b1"), "control told before the answer: {:?}", r.told.lock().unwrap().last());
    assert!(before.elapsed() < Duration::from_secs(2), "answered in {:?}", before.elapsed());

    // Control stalls: the call waits its bound, no more, and still shares.
    r.stall.store(true, Ordering::SeqCst);
    let before = std::time::Instant::now();
    let (status, body) =
        r.d.raw("POST", "/api/acl", Some(json!({ "session": s, "principal": "account:b2", "role": "viewer" })));
    let took = before.elapsed();
    assert_eq!(status, 200, "{body}");
    assert!(took >= Duration::from_millis(1900) && took < Duration::from_secs(5), "answered in {took:?}");
    assert!(!told_of("b2"));
    let grants = r.d.get("/api/acl")["grants"].clone();
    assert!(grants.as_array().unwrap().iter().any(|g| g["principal"] == "account:b2"), "{grants}");
    r.stall.store(false, Ordering::SeqCst);
}

/// Only the machine's owner: someone a session is shared with, whatever
/// their role, neither reads a session's links nor ends one.
#[test]
fn only_the_owner_lists_and_revokes_links() {
    const FRIEND: &str = "friend@example.com";
    let d = arugulad!("links-owner")
        .args(["--owner", "me@example.com", "--tailscale-socket", "/nonexistent/sock"])
        .wait_secs(10)
        .start();
    d.wait_for("a session", || d.get("/api/panes")[0]["session"].is_u64());
    let s = session(&d);
    let id = mint(&d, s, &DeviceKeys::generate());
    for role in ["viewer", "editor", "owner"] {
        d.post("/api/acl", json!({ "session": s, "principal": format!("tailnet:{FRIEND}"), "role": role }));
        for (method, path) in [
            ("GET", "/api/links".to_owned()),
            ("GET", format!("/api/links?session={s}")),
            ("DELETE", format!("/api/links/{id}")),
        ] {
            let (status, _, why) = d.tcp(method, &path, &[("tailscale-user-login", FRIEND)], None);
            assert_eq!(status, 403, "{role}: {method} {path}: {why}");
        }
    }
    assert_eq!(d.get("/api/links").as_array().unwrap().len(), 1, "still there");
    // The owner over the tailnet, as on the socket.
    let (status, _, why) =
        d.tcp("DELETE", &format!("/api/links/{id}"), &[("tailscale-user-login", "me@example.com")], None);
    assert_eq!(status, 200, "{why}");
    assert_eq!(d.get("/api/links"), json!([]));
}

/// #2307: a link opens on its own key, on a machine with no device
/// certificate at all (joined on control's word), as a viewer of the one
/// session it's for: it watches a pane there, types into none, reads no
/// other session and none of the owner's lists. Remote input off doesn't
/// change that or close it. The remote sessions log says it came by its
/// link, as a viewer.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_link_opens_on_its_own_key_as_a_viewer_of_its_session() {
    let r = rig_joined(&["--no-relay"], true).await;
    let other = r.d.post("/api/run", json!({ "command": "sleep 600", "session": "other" }))["pane"].as_u64().unwrap();
    let panes = r.d.get("/api/panes");
    let session_of =
        |pane: u64| panes.as_array().unwrap().iter().find(|p| p["id"] == pane).unwrap()["session"].as_u64().unwrap();
    let pane = panes[0]["id"].as_u64().unwrap();
    let s = session_of(pane);
    assert_ne!(session_of(other), s);
    let key = DeviceKeys::generate();
    mint(&r.d, s, &key);
    let (mut ws, ch, said) = open(&r, &key).await;
    assert!(Welcome::decode(&said).is_some(), "welcomed: {:?}", Refusal::decode(&said));

    let send = |id: u32, pane: u64| {
        let head = RequestHead {
            method: "POST".into(),
            path: format!("/api/panes/{pane}/send"),
            content_type: Some("application/json".into()),
            stream: false,
            headers: Default::default(),
        };
        ch.seal(&Msg::Request { id, head, body: br#"{"text":"echo hi"}"#.to_vec() }).unwrap()
    };
    let check = async |ws: &mut Ws, base: u32| {
        assert_eq!(ask(ws, &ch, base, "GET", &format!("/api/panes/{pane}/capture")).await, 200, "its session's pane");
        assert_ne!(ask(ws, &ch, base + 1, "GET", &format!("/api/panes/{other}/capture")).await, 200, "another's");
        assert_eq!(ask(ws, &ch, base + 2, "GET", "/api/links").await, 403);
        for w in send(base + 3, pane) {
            ws.send(Message::Binary(w.into())).await.unwrap();
        }
        let status = loop {
            match next(ws, &ch).await.expect("an answer") {
                Msg::Response { id, head, .. } if id == base + 3 => break head.status,
                _ => continue,
            }
        };
        assert_eq!(status, 403, "a link types into nothing");
    };
    check(&mut ws, 1).await;
    // Remote input off: the link was only ever a viewer, so it stays open
    // past the machine's next look at the switch, and is just as it was.
    std::fs::write(r.d.state.join("sharing.json"), r#"{ "remote_input": false }"#).unwrap();
    tokio::time::sleep(Duration::from_secs(3)).await;
    check(&mut ws, 10).await;

    let log = std::fs::read_to_string(r.d.state.join("remote-sessions.jsonl")).unwrap();
    let opened: Vec<Value> =
        log.lines().filter_map(|l| serde_json::from_str::<Value>(l).ok()).filter(|l| l["event"] == "open").collect();
    assert_eq!(opened.len(), 1, "{log}");
    assert_eq!((opened[0]["by"].as_str(), opened[0]["role"].as_str()), (Some("link"), Some("viewer")), "{log}");
}
