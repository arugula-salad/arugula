//! Machine tokens (aru-141): a channel let in by control's token instead
//! of a device key. The role in the token decides what it may do; a token
//! for another machine, from another key, out of date or used twice is
//! refused; remote input off here makes everyone a viewer and closes a
//! channel that could type; control's word that a sign-in ended closes its
//! channels (Arugula #2311); a locked team's machine lets in its owners
//! alone, whatever control minted (Arugula #2347); and each channel is in
//! the remote sessions log, which only the owner reads back (Arugula
//! #1094).

// Over the daemon's Unix socket; Windows gets its named pipe in M56 (#219).
#![cfg(unix)]

use std::time::Duration;

use arugula_control_wire::machine_token::{TokenHello, USE};
use arugula_e2e::{
    Cert, DeviceKeys, Kind,
    channel::{Channel, Initiator, Msg, Refusal, RequestHead, Welcome, prologue},
};
use arugula_testkit::{Daemon, arugulad};
use axum::{Json, Router, routing::get};
use base64::Engine as _;
use ed25519_dalek::{Signer as _, SigningKey};
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio_tungstenite::tungstenite::Message;

type Ws = tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

fn b64(b: &[u8]) -> String {
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(b)
}

/// The issuer's key in these tests.
fn issuer() -> SigningKey {
    SigningKey::from_bytes(&[42; 32])
}

/// What control answers `/api/daemon/team`.
type Team = std::sync::Arc<std::sync::Mutex<Value>>;

/// A control that publishes the issuer's key and trusts this daemon, and
/// says on the daemon's relay socket what's sent on `relay`.
async fn fake_control(certs: Vec<Cert>, relay: tokio::sync::broadcast::Sender<String>) -> String {
    fake_control_with(certs, relay, Team::default()).await
}

/// [`fake_control`], answering a team machine's `/api/daemon/team` with
/// what `team` holds.
async fn fake_control_with(certs: Vec<Cert>, relay: tokio::sync::broadcast::Sender<String>, team: Team) -> String {
    let trust = json!({ "certs": certs, "revocations": [] });
    let jwks = json!({ "keys": [{
        "kty": "OKP", "crv": "Ed25519", "kid": "k1", "alg": "EdDSA", "use": "sig",
        "x": b64(issuer().verifying_key().as_bytes()),
    }]});
    let app = Router::new()
        .route("/control.json", get(|| async { Json(json!({ "control": true, "daemon_auth": 2 })) }))
        .route("/.well-known/jwks.json", get(move || async move { Json(jwks) }))
        .route("/api/daemon/trust", get(move || async move { Json(trust) }))
        .route("/api/daemon/peers", get(|| async { Json(json!({})) }))
        .route("/api/daemon/push-subs", get(|| async { Json(json!({ "subs": [] })) }))
        .route("/api/daemon/access", axum::routing::post(|| async { Json(json!({})) }))
        .route("/api/daemon/team", get(move || async move { Json(team.lock().unwrap().clone()) }))
        .route("/api/relay/dial", get(move |up: axum::extract::WebSocketUpgrade| dial(up, relay.subscribe())));
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let at = format!("http://{}", l.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(l, app).await.unwrap() });
    at
}

/// The daemon's relay socket: what the test sends goes down it as text;
/// what the daemon sends is read and dropped.
async fn dial(
    up: axum::extract::WebSocketUpgrade,
    mut said: tokio::sync::broadcast::Receiver<String>,
) -> axum::response::Response {
    up.on_upgrade(move |ws| async move {
        let (mut tx, mut rx) = ws.split();
        tokio::spawn(async move { while let Some(Ok(_)) = rx.next().await {} });
        while let Ok(t) = said.recv().await {
            if tx.send(axum::extract::ws::Message::Text(t.into())).await.is_err() {
                break;
            }
        }
    })
}

struct Rig {
    d: Daemon,
    /// Text for the daemon's relay socket, as control would send it.
    relay: tokio::sync::broadcast::Sender<String>,
    daemon: DeviceKeys,
    control: String,
    /// The account's root and its certificates, the daemon's among them.
    root: String,
    certs: Vec<Cert>,
}

/// A machine joined to a control that publishes the issuer's key.
async fn rig() -> Rig {
    let device = DeviceKeys::generate();
    let mut root = Cert::new(&device, "a1", Kind::Browser, "laptop");
    root.sign_with(&device);
    let mut d = arugulad!("tokens")
        .no_provider()
        .no_tailscale()
        .args(["--direct-url", "http://127.0.0.1:0"])
        .wait_secs(30)
        .start();
    let daemon = DeviceKeys::load_or_create(&d.state.join("daemon.key")).unwrap();
    let mut cert = Cert::new(&daemon, "a1", Kind::Daemon, "test");
    cert.sign_with(&device);
    let certs = vec![root, cert.clone()];
    let relay = tokio::sync::broadcast::channel(8).0;
    let control = fake_control(certs.clone(), relay.clone()).await;
    let saved = json!({
        "url": control,
        "trust": { "account": "a1", "root": device.id() },
        "cert": cert,
        "certs": certs,
        "login": "me",
    });
    std::fs::write(d.state.join("control.json"), saved.to_string()).unwrap();
    d.stop();
    d.start();
    d.wait_for("joined", || d.get("/api/host")["control_state"]["state"] == "joined");
    d.wait_for("a session", || d.get("/api/panes")[0]["session"].is_u64());
    Rig { d, relay, daemon, control, root: device.id(), certs }
}

fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs()
}

/// A token as the hub signs one, with `edit` applied to its claims.
fn token(r: &Rig, role: &str, jti: &str, key: &SigningKey, edit: impl FnOnce(&mut Value)) -> String {
    signed(&r.control, &r.daemon.id(), role, jti, key, edit)
}

/// A token from the hub at `iss` for machine `aud`.
fn signed(iss: &str, aud: &str, role: &str, jti: &str, key: &SigningKey, edit: impl FnOnce(&mut Value)) -> String {
    let mut claims = json!({
        "iss": iss, "sub": "acct-b", "aud": aud, "use": USE, "role": role,
        "name": "bee", "iat": now(), "exp": now() + 300, "jti": jti,
    });
    edit(&mut claims);
    let h = b64(&serde_json::to_vec(&json!({ "alg": "EdDSA", "typ": "JWT", "kid": "k1" })).unwrap());
    let p = b64(&serde_json::to_vec(&claims).unwrap());
    let s = b64(&key.sign(format!("{h}.{p}").as_bytes()).to_bytes());
    format!("{h}.{p}.{s}")
}

/// A channel at `/e2e` presenting `token`, with a key made for it: the
/// socket, the channel, and what message 2 said.
async fn open(r: &Rig, token: String) -> (Ws, Channel, Vec<u8>) {
    open_at(r, format!("ws://127.0.0.1:{}/e2e", r.d.port), token).await
}

/// [`open`], at `req` (`/e2e` with a key in its URL, or headers).
async fn open_at(
    r: &Rig,
    req: impl tokio_tungstenite::tungstenite::client::IntoClientRequest + Unpin,
    token: String,
) -> (Ws, Channel, Vec<u8>) {
    let (mut ws, _) = tokio_tungstenite::connect_async(req).await.unwrap();
    let key = DeviceKeys::generate();
    let hello = TokenHello { machine_token: token }.encode();
    let (init, m1) = Initiator::start_with(&key, &r.daemon.noise_public, &prologue(&r.daemon.id()), &hello).unwrap();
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

/// What message 2 refused, or None for a welcome.
fn refused(said: &[u8]) -> Option<Refusal> {
    match Refusal::decode(said) {
        Some(r) => Some(r),
        None => {
            assert!(serde_json::from_slice::<Welcome>(said).is_ok(), "neither a welcome nor a refusal");
            None
        }
    }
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
    ask_json(ws, ch, id, method, path).await.0
}

/// One request over the channel: its status and its body, as JSON (null
/// when it isn't).
async fn ask_json(ws: &mut Ws, ch: &Channel, id: u32, method: &str, path: &str) -> (u16, Value) {
    send_json(ws, ch, id, method, path, None).await
}

/// [`ask_json`], with a JSON body.
async fn send_json(ws: &mut Ws, ch: &Channel, id: u32, method: &str, path: &str, body: Option<Value>) -> (u16, Value) {
    let head = RequestHead {
        method: method.into(),
        path: path.into(),
        content_type: body.as_ref().map(|_| "application/json".into()),
        stream: false,
        headers: Default::default(),
    };
    let body = body.map(|b| serde_json::to_vec(&b).unwrap()).unwrap_or_default();
    for w in ch.seal(&Msg::Request { id, head, body }).unwrap() {
        ws.send(Message::Binary(w.into())).await.unwrap();
    }
    let mut body = Vec::new();
    loop {
        match next(ws, ch).await.expect("an answer") {
            Msg::Response { id: got, head, body: part } if got == id => {
                body.extend(part);
                if !head.more {
                    return (head.status, serde_json::from_slice(&body).unwrap_or(Value::Null));
                }
            }
            _ => continue,
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_token_lets_in_its_role_and_nothing_more() {
    let r = rig().await;
    let k = issuer();
    // The owner lists the read-only links, which only an owner may.
    let (mut ws, ch, said) = open(&r, token(&r, "owner", "t1", &k, |_| {})).await;
    assert!(refused(&said).is_none());
    assert_eq!(ask(&mut ws, &ch, 1, "GET", "/api/links").await, 200);
    // A viewer gets in and can't.
    let (mut ws, ch, said) = open(&r, token(&r, "viewer", "t2", &k, |_| {})).await;
    assert!(refused(&said).is_none());
    assert_eq!(ask(&mut ws, &ch, 1, "GET", "/api/links").await, 403);
}

/// Arugula #1002: another machine's token reaches the agents here and
/// nothing else, as a daemon's device key did (#399); `drives` is that too
/// on a machine that isn't hosted. Its calls name the machine that asked.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_machines_token_reaches_only_the_agents() {
    let r = rig().await;
    let k = issuer();
    for (i, role) in ["agents", "drives"].into_iter().enumerate() {
        let jti = format!("m{i}");
        let (mut ws, ch, said) = open(&r, token(&r, role, &jti, &k, |c| c["from"] = json!("caller-machine"))).await;
        assert!(refused(&said).is_none(), "{role} wasn't let in");
        for (id, path) in [(1, "/api/links"), (2, "/api/panes"), (3, "/api/host")] {
            let (status, body) = ask_json(&mut ws, &ch, id, "GET", path).await;
            assert_eq!(status, 403, "{role} reached {path}");
            assert!(body["error"].as_str().unwrap_or_default().contains("/api/a2a/"), "{body}");
        }
        // The agent catalog answers (off in Labs here: its own 404, not
        // the channel's refusal).
        let (status, body) = ask_json(&mut ws, &ch, 4, "GET", "/api/a2a/agents").await;
        assert_ne!(status, 403, "{role} didn't reach the agents: {body}");
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_bad_token_is_refused_and_says_why() {
    let r = rig().await;
    let k = issuer();
    let cases: Vec<(&str, String)> = vec![
        ("another machine", token(&r, "owner", "b1", &k, |c| c["aud"] = json!("someone-else"))),
        ("another key", token(&r, "owner", "b2", &SigningKey::from_bytes(&[9; 32]), |_| {})),
        ("another issuer", token(&r, "owner", "b3", &k, |c| c["iss"] = json!("https://elsewhere.example"))),
        (
            "out of date",
            token(&r, "owner", "b4", &k, |c| {
                c["iat"] = json!(now() - 900);
                c["exp"] = json!(now() - 600);
            }),
        ),
        (
            "an ID token",
            token(&r, "owner", "b5", &k, |c| {
                c.as_object_mut().unwrap().remove("use");
            }),
        ),
    ];
    for (what, t) in cases {
        let (_ws, _ch, said) = open(&r, t).await;
        let no = refused(&said).unwrap_or_else(|| panic!("{what} was let in"));
        assert_eq!(no.refused, "machine-token", "{what}");
    }
    // A good token works once.
    let t = token(&r, "editor", "once", &k, |_| {});
    let (_ws, _ch, said) = open(&r, t.clone()).await;
    assert!(refused(&said).is_none());
    let (_ws, _ch, said) = open(&r, t).await;
    assert_eq!(refused(&said).expect("a replay").message, "already used");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_token_taken_before_a_restart_is_refused_after_it() {
    let mut r = rig().await;
    let k = issuer();
    let t = token(&r, "editor", "before", &k, |_| {});
    let (_ws, _ch, said) = open(&r, t.clone()).await;
    assert!(refused(&said).is_none());
    // `iat` is whole seconds: let the next one start in a later second.
    tokio::time::sleep(Duration::from_millis(1100)).await;
    r.d.stop();
    r.d.start();
    r.d.wait_for("joined", || r.d.get("/api/host")["control_state"]["state"] == "joined");
    // The new daemon never saw it taken, and refuses it anyway.
    let (_ws, _ch, said) = open(&r, t).await;
    let no = refused(&said).expect("a token from before the restart");
    assert_eq!(no.refused, "machine-token");
    assert!(no.message.contains("before this machine started"), "{}", no.message);
    // A new one gets in.
    let (_ws, _ch, said) = open(&r, token(&r, "editor", "after", &k, |_| {})).await;
    assert!(refused(&said).is_none());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn remote_input_off_makes_everyone_a_viewer() {
    let r = rig().await;
    let k = issuer();
    let (mut open_ws, open_ch, _) = open(&r, token(&r, "owner", "r1", &k, |_| {})).await;
    assert_eq!(ask(&mut open_ws, &open_ch, 1, "GET", "/api/links").await, 200);
    std::fs::write(r.d.state.join("sharing.json"), r#"{ "remote_input": false }"#).unwrap();
    // The owner's open channel closes within a few seconds.
    let closed =
        tokio::time::timeout(Duration::from_secs(8), async { while next(&mut open_ws, &open_ch).await.is_some() {} })
            .await;
    assert!(closed.is_ok(), "a channel that could type stayed open with remote input off");
    // A new one is a viewer's.
    let (mut ws, ch, said) = open(&r, token(&r, "owner", "r2", &k, |_| {})).await;
    assert!(refused(&said).is_none());
    assert_eq!(ask(&mut ws, &ch, 1, "GET", "/api/links").await, 403);
    // Arugula #1210: the owner still watches their own sessions (this
    // machine is in no team, and nothing is shared), and types into none.
    let pane = r.d.get("/api/panes")[0]["id"].as_u64().unwrap();
    assert_eq!(ask(&mut ws, &ch, 2, "GET", &format!("/api/panes/{pane}/capture")).await, 200);
    let (status, body) =
        send_json(&mut ws, &ch, 3, "POST", &format!("/api/panes/{pane}/send"), Some(json!({ "text": "echo hi" })))
            .await;
    assert_eq!(status, 403, "the owner typed with remote input off: {body}");
    // Arugula #1849: the refusal says why, and where it's turned on.
    assert!(body.to_string().contains("arugulad sharing remote-input on"), "{body}");
    drop(ws);
    // Both are in the log, opened and closed.
    r.d.wait_for("the log's closes", || {
        let log = std::fs::read_to_string(r.d.state.join("remote-sessions.jsonl")).unwrap_or_default();
        let lines: Vec<Value> = log
            .lines()
            .filter_map(|l| serde_json::from_str::<Value>(l).ok())
            .filter(|l| l["event"] != "start")
            .collect();
        let opened: Vec<&str> =
            lines.iter().filter(|l| l["event"] == "open").filter_map(|l| l["role"].as_str()).collect();
        let closes = lines.iter().filter(|l| l["event"] == "close").count();
        opened == ["owner", "viewer"]
            && closes == 2
            && lines.iter().all(|l| l["account"] == "acct-b" && l["by"] == "token")
    });
}

/// Arugula #2311: control's word that a sign-in ended (`tokens.ended` on
/// the relay socket) closes the channels its tokens opened at once, and a
/// token it names, made before and shown after, opens none. The account's
/// other sign-ins carry on until control ends them all; a token made after
/// that is control's word since, and gets in.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn control_ending_a_sign_in_closes_its_channels() {
    let r = rig().await;
    let k = issuer();
    r.d.wait_for("the relay socket", || r.d.get("/api/host")["control_state"]["connected"] == true);
    let sid = |s: &'static str| move |c: &mut Value| c["sid"] = json!(s);
    let (mut ws, ch, said) = open(&r, token(&r, "owner", "e1", &k, sid("s1"))).await;
    assert!(refused(&said).is_none());
    let (mut other_ws, other_ch, said) = open(&r, token(&r, "owner", "e2", &k, sid("s2"))).await;
    assert!(refused(&said).is_none());
    let late = token(&r, "owner", "e3", &k, sid("s1"));
    let ended =
        |sessions: Value| json!({ "t": "tokens.ended", "account": "acct-b", "sessions": sessions, "before": now() });
    r.relay.send(ended(json!(["s1"])).to_string()).unwrap();
    let closed =
        tokio::time::timeout(Duration::from_secs(5), async { while next(&mut ws, &ch).await.is_some() {} }).await;
    assert!(closed.is_ok(), "an ended sign-in's channel stayed open");
    let (_ws, _ch, said) = open(&r, late).await;
    let no = refused(&said).expect("a token of the ended sign-in");
    assert!(no.message.contains("ended"), "{}", no.message);
    assert_eq!(ask(&mut other_ws, &other_ch, 1, "GET", "/api/links").await, 200, "another sign-in's channel");
    // Every sign-in of the account (`sessions` absent): the other goes too.
    let mut all = ended(Value::Null);
    all.as_object_mut().unwrap().remove("sessions");
    r.relay.send(all.to_string()).unwrap();
    let closed =
        tokio::time::timeout(Duration::from_secs(5), async { while next(&mut other_ws, &other_ch).await.is_some() {} })
            .await;
    assert!(closed.is_ok(), "a channel stayed open when every sign-in ended");
    // `iat` is whole seconds: a token made in a later one is let in.
    tokio::time::sleep(Duration::from_millis(1100)).await;
    let (mut ws, ch, said) = open(&r, token(&r, "owner", "e4", &k, sid("s3"))).await;
    assert!(refused(&said).is_none());
    assert_eq!(ask(&mut ws, &ch, 1, "GET", "/api/links").await, 200);
}

/// Control's answer for team `tm_1`: owners `a1` (this machine's account)
/// and `acct-o`, editor `acct-b`; locked or not.
fn team_answer(locked: bool) -> Value {
    let member = |account: &str, role: &str| json!({ "account": account, "root": "r", "role": role, "name": account });
    json!({
        "team": { "team": "tm_1", "founder": "a1", "founder_root": "r" },
        "locked": locked,
        "rosters": [{
            "v": 1, "team": "tm_1", "name": "Acme", "version": 2, "at": 1, "by": "d", "sig": "",
            "members": [member("a1", "owner"), member("acct-o", "owner"), member("acct-b", "editor")],
        }],
        "certs": {},
    })
}

/// Arugula #2347: a machine joined into a team on control's word (one
/// click, or a join token) holds no pin, yet keeps its team's lock itself.
/// Once a refresh hears the team is locked, a non-owner's channel closes,
/// and a non-owner's token is refused even though control minted it: an
/// editor's, one that says owner for someone the roster doesn't, and
/// another machine's. An owner's channel stays, and an owner's token gets
/// in. Unlocked, the editor gets in again.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_locked_teams_machine_lets_in_its_owners_alone() {
    let team: Team = std::sync::Arc::new(std::sync::Mutex::new(team_answer(false)));
    let mut d = arugulad!("tokens-locked")
        .no_provider()
        .no_tailscale()
        .args(["--direct-url", "http://127.0.0.1:0"])
        .wait_secs(30)
        .start();
    let daemon = DeviceKeys::load_or_create(&d.state.join("daemon.key")).unwrap();
    let mut cert = Cert::new(&daemon, "a1", Kind::Daemon, "test");
    cert.sign_with(&daemon);
    let relay = tokio::sync::broadcast::channel(8).0;
    let control = fake_control_with(vec![], relay.clone(), team.clone()).await;
    let joined = json!({ "id": "tm_1", "name": "Acme" });
    let saved = json!({ "url": control, "by_control": { "at": 1, "team": joined }, "cert": cert, "login": "me" });
    std::fs::write(d.state.join("control.json"), saved.to_string()).unwrap();
    d.stop();
    d.start();
    d.wait_for("joined", || d.get("/api/host")["control_state"]["state"] == "joined");
    d.wait_for("the relay socket", || d.get("/api/host")["control_state"]["connected"] == true);
    d.wait_for("a session", || d.get("/api/panes")[0]["session"].is_u64());
    let r = Rig { d, relay, daemon, control, root: String::new(), certs: vec![] };
    let k = issuer();
    let acct = |a: &'static str| move |c: &mut Value| c["sub"] = json!(a);

    // Unlocked: the editor and an owner both get in.
    let (mut editor_ws, editor_ch, said) = open(&r, token(&r, "editor", "l1", &k, |_| {})).await;
    assert!(refused(&said).is_none(), "the editor, unlocked");
    let (mut owner_ws, owner_ch, said) = open(&r, token(&r, "owner", "l2", &k, acct("acct-o"))).await;
    assert!(refused(&said).is_none(), "an owner, unlocked");

    // Control locks the team and says to look again: the editor's channel
    // closes; the owner's stays.
    *team.lock().unwrap() = team_answer(true);
    r.relay.send("trust".into()).unwrap();
    let closed = tokio::time::timeout(Duration::from_secs(10), async {
        while next(&mut editor_ws, &editor_ch).await.is_some() {}
    })
    .await;
    assert!(closed.is_ok(), "a non-owner's channel stayed open on a locked team's machine");
    assert_eq!(ask(&mut owner_ws, &owner_ch, 1, "GET", "/api/host").await, 200, "the owner's channel");

    // Non-owners' tokens are refused, though control minted them.
    let cases = [
        ("an editor's", token(&r, "editor", "l3", &k, |_| {})),
        ("an owner's token for the roster's editor", token(&r, "owner", "l4", &k, |_| {})),
        ("a guest's", token(&r, "guest", "l5", &k, acct("acct-x"))),
        ("a non-owner's machine", token(&r, "agents", "l6", &k, |c| c["from"] = json!("m2"))),
    ];
    for (what, t) in cases {
        let (_ws, _ch, said) = open(&r, t).await;
        let no = refused(&said).unwrap_or_else(|| panic!("{what} was let in while locked"));
        assert!(no.message.contains("locked"), "{what}: {}", no.message);
    }
    // An owner's token, and an owner's machine's, get in.
    let (mut ws, ch, said) = open(&r, token(&r, "owner", "l7", &k, acct("acct-o"))).await;
    assert!(refused(&said).is_none(), "an owner, locked");
    assert_eq!(ask(&mut ws, &ch, 1, "GET", "/api/host").await, 200);
    let (_ws, _ch, said) = open(
        &r,
        token(&r, "agents", "l8", &k, |c| {
            c["sub"] = json!("acct-o");
            c["from"] = json!("m3");
        }),
    )
    .await;
    assert!(refused(&said).is_none(), "an owner's machine, locked");

    // Unlocked: the editor gets in again.
    *team.lock().unwrap() = team_answer(false);
    r.relay.send("trust".into()).unwrap();
    let mut n = 0;
    let back = tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            n += 1;
            let (_ws, _ch, said) = open(&r, token(&r, "editor", &format!("u{n}"), &k, |_| {})).await;
            if refused(&said).is_none() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
    })
    .await;
    assert!(back.is_ok(), "the editor stayed out once the team was unlocked");
}

/// The window key the desktop app makes from the daemon's local token
/// (`localauth::window_key`).
fn window_key(r: &Rig) -> String {
    use sha2::Digest as _;
    "ilw_".to_owned() + &hex::encode(sha2::Sha256::digest(format!("arugula window key\0{}", r.d.token())))
}

/// Arugula #1861: with remote input off, the desktop app's channel to its
/// own machine (on loopback, with the window key) is one of the machine's
/// own windows: its owner types. Nothing else passes as one: no key, the
/// page key, another key, or a request `tailscale serve` passed on stays a
/// viewer; and turning remote input off doesn't close the window's channel.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn remote_input_off_doesnt_hold_the_machines_own_window() {
    use tokio_tungstenite::tungstenite::client::IntoClientRequest as _;
    let r = rig().await;
    let k = issuer();
    // `localhost`: the rig names 127.0.0.1 as this daemon's direct URL, a
    // name serve would pass requests on with, which is never a window's.
    let e2e = format!("ws://localhost:{}/e2e", r.d.port);
    let pane = r.d.get("/api/panes")[0]["id"].as_u64().unwrap();
    let send = format!("/api/panes/{pane}/send");
    let typed = |status: u16, body: &Value| status == 200 || panic!("the window couldn't type: {status} {body}");
    // Open with it on: off doesn't close it.
    let url = format!("{e2e}?arugula_key={}", window_key(&r));
    let (mut on_ws, on_ch, _) = open_at(&r, url.clone(), token(&r, "owner", "w0", &k, |_| {})).await;
    // The log says it's the window's.
    r.d.wait_for("the window in the log", || {
        let log = std::fs::read_to_string(r.d.state.join("remote-sessions.jsonl")).unwrap_or_default();
        log.lines().filter_map(|l| serde_json::from_str::<Value>(l).ok()).any(|l| l["by"] == "window")
    });
    std::fs::write(r.d.state.join("sharing.json"), r#"{ "remote_input": false }"#).unwrap();
    tokio::time::sleep(Duration::from_secs(5)).await;
    let (status, body) = send_json(&mut on_ws, &on_ch, 1, "POST", &send, Some(json!({ "text": "echo hi" }))).await;
    assert!(typed(status, &body));
    // One opened with it off types too, and reaches the owner's API.
    let (mut ws, ch, said) = open_at(&r, url, token(&r, "owner", "w1", &k, |_| {})).await;
    assert!(refused(&said).is_none());
    assert_eq!(ask(&mut ws, &ch, 1, "GET", "/api/links").await, 200);
    let (status, body) = send_json(&mut ws, &ch, 2, "POST", &send, Some(json!({ "text": "echo hi" }))).await;
    assert!(typed(status, &body));
    // Not without the window key.
    let held = async |req, jti: &str| {
        let (mut ws, ch, said) = open_at(&r, req, token(&r, "owner", jti, &k, |_| {})).await;
        assert!(refused(&said).is_none());
        let (status, body) = send_json(&mut ws, &ch, 1, "POST", &send, Some(json!({ "text": "echo hi" }))).await;
        assert_eq!(status, 403, "{jti} typed with remote input off: {body}");
    };
    held(e2e.clone().into_client_request().unwrap(), "no-key").await;
    let page_key = {
        use sha2::Digest as _;
        "ilp_".to_owned() + &hex::encode(sha2::Sha256::digest(format!("arugula page key\0{}", r.d.token())))
    };
    held(format!("{e2e}?arugula_key={page_key}").into_client_request().unwrap(), "page-key").await;
    held(format!("{e2e}?arugula_key=ilw_{}", "0".repeat(64)).into_client_request().unwrap(), "wrong-key").await;
    let mut header = e2e.as_str().into_client_request().unwrap();
    header.headers_mut().insert("x-arugula-key", window_key(&r).parse().unwrap());
    header.headers_mut().insert("tailscale-user-login", "me@example.com".parse().unwrap());
    held(header, "through-serve").await;
    // Only its token's role: a viewer's token in the window still watches.
    let window = format!("{e2e}?arugula_key={}", window_key(&r));
    let (mut ws, ch, _) = open_at(&r, window, token(&r, "viewer", "w-viewer", &k, |_| {})).await;
    let (status, body) = send_json(&mut ws, &ch, 1, "POST", &send, Some(json!({ "text": "echo hi" }))).await;
    assert!(matches!(status, 403 | 404), "a viewer's token typed in the window: {status} {body}");
    // The window key alone is no key to the API, nor to `/ws`.
    let ws = format!("ws://localhost:{}/ws?arugula_key={}", r.d.port, window_key(&r));
    assert!(tokio_tungstenite::connect_async(ws).await.is_err(), "the window key opened /ws");
    let resp = reqwest::Client::new()
        .get(format!("http://localhost:{}/api/links", r.d.port))
        .header("x-arugula-key", window_key(&r))
        .send()
        .await
        .unwrap();
    assert!(resp.status().is_client_error(), "{}", resp.status());
}

/// Arugula #1194: the machine menu reads whether people may type here from
/// `/api/host`, through control too; and the answer Getting started sends
/// as a machine joins is refused through control, owner or not, leaving the
/// switch as it was.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn remote_input_shows_through_control_and_isnt_set_through_it() {
    let r = rig().await;
    let k = issuer();
    let (mut ws, ch, said) = open(&r, token(&r, "owner", "s1", &k, |_| {})).await;
    assert!(refused(&said).is_none());
    let (status, host) = ask_json(&mut ws, &ch, 1, "GET", "/api/host").await;
    assert_eq!(status, 200, "{host}");
    assert_eq!(host["features"]["remote_input"], true);
    for (id, on) in [(2, false), (3, true)] {
        let body = Some(json!({ "remote_input": on }));
        let (status, v) = send_json(&mut ws, &ch, id, "POST", "/api/setup/control", body).await;
        assert_eq!(status, 403, "{v}");
        assert!(v.to_string().contains("on the machine itself"), "{v}");
    }
    assert!(!r.d.state.join("sharing.json").exists(), "nothing written");
    // Turned off on the machine: a new channel (a viewer's now) reads that.
    drop(ws);
    std::fs::write(r.d.state.join("sharing.json"), r#"{ "remote_input": false }"#).unwrap();
    let (mut ws, ch, _) = open(&r, token(&r, "owner", "s2", &k, |_| {})).await;
    let (status, host) = ask_json(&mut ws, &ch, 1, "GET", "/api/host").await;
    assert_eq!(status, 200, "{host}");
    assert_eq!(host["features"]["remote_input"], false);
    let (status, _) =
        send_json(&mut ws, &ch, 2, "POST", "/api/setup/control", Some(json!({ "remote_input": true }))).await;
    assert_eq!(status, 403);
    assert_eq!(std::fs::read_to_string(r.d.state.join("sharing.json")).unwrap(), r#"{ "remote_input": false }"#);
}

/// Remote input off holds for a session shared with someone, too: a guest
/// whose token gives nothing machine-wide types into a session shared with
/// them as an editor while it's on; with it off, their channel that could
/// type closes, and a new one only watches that session.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn remote_input_off_makes_a_shared_guest_a_viewer() {
    let r = rig().await;
    let k = issuer();
    let panes = r.d.get("/api/panes");
    let (pane, session) = (panes[0]["id"].as_u64().unwrap(), panes[0]["session"].as_u64().unwrap());
    r.d.post("/api/acl", json!({ "session": session, "principal": "account:acct-b", "role": "editor", "root": "-" }));
    let send = format!("/api/panes/{pane}/send");
    let typed = || Some(json!({ "text": "echo hi" }));
    let (mut open_ws, open_ch, said) = open(&r, token(&r, "guest", "g1", &k, |_| {})).await;
    assert!(refused(&said).is_none());
    // Trusted with the owner's pane (M14), as an editor needs to be to type.
    // (Asked over an owner's channel: this machine's TCP port is control's.)
    let (mut owner_ws, owner_ch, _) = open(&r, token(&r, "owner", "o1", &k, |_| {})).await;
    let op =
        json!({ "type": "pane", "pane": pane, "op": { "op": "grant_trust", "to": "account:acct-b", "minutes": 30 } });
    for w in owner_ch.seal(&Msg::Text(op.to_string())).unwrap() {
        owner_ws.send(Message::Binary(w.into())).await.unwrap();
    }
    let mut id = 0;
    let typed_in = tokio::time::timeout(Duration::from_secs(8), async {
        loop {
            id += 1;
            if send_json(&mut open_ws, &open_ch, id, "POST", &send, typed()).await.0 == 200 {
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    })
    .await;
    assert!(typed_in.is_ok(), "the share and the trust let them type");
    std::fs::write(r.d.state.join("sharing.json"), r#"{ "remote_input": false }"#).unwrap();
    let closed =
        tokio::time::timeout(Duration::from_secs(8), async { while next(&mut open_ws, &open_ch).await.is_some() {} })
            .await;
    assert!(closed.is_ok(), "a shared guest's channel stayed open with remote input off");
    // A new one watches the shared session and can't type into it.
    let (mut ws, ch, said) = open(&r, token(&r, "guest", "g2", &k, |_| {})).await;
    assert!(refused(&said).is_none());
    let (status, body) = send_json(&mut ws, &ch, 1, "POST", &send, typed()).await;
    assert_eq!(status, 403, "a shared guest typed with remote input off: {body}");
    assert_eq!(ask(&mut ws, &ch, 2, "GET", &format!("/api/panes/{pane}/capture")).await, 200);
    // An editor's token, with the same share, is held to a viewer too.
    let (mut ws, ch, said) = open(&r, token(&r, "editor", "e1", &k, |_| {})).await;
    assert!(refused(&said).is_none());
    let (status, body) = send_json(&mut ws, &ch, 1, "POST", &send, typed()).await;
    assert_eq!(status, 403, "a shared editor typed with remote input off: {body}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_remote_sessions_log_is_the_owners_to_read() {
    let r = rig().await;
    let k = issuer();
    // A viewer and an editor come; neither may read who else did.
    let (mut viewer, vch, _) = open(&r, token(&r, "viewer", "l1", &k, |_| {})).await;
    assert_eq!(ask(&mut viewer, &vch, 1, "GET", "/api/remote-sessions").await, 403);
    let (mut editor, ech, _) = open(&r, token(&r, "editor", "l2", &k, |_| {})).await;
    assert_eq!(ask(&mut editor, &ech, 1, "GET", "/api/remote-sessions").await, 403);
    // The viewer leaves.
    drop(viewer);
    r.d.wait_for("the viewer's close", || {
        let log = std::fs::read_to_string(r.d.state.join("remote-sessions.jsonl")).unwrap_or_default();
        log.lines().any(|l| l.contains(r#""event":"close""#))
    });
    // The owner, through control, reads them back: newest first, each open
    // paired with its close, and whether they may type. The owner's token
    // names its sign-in and how it signed in, and the log keeps both
    // (Arugula #2312).
    let signed_in = |c: &mut Value| {
        c["sid"] = json!("0123456789abcdef");
        c["via"] = json!("cli");
    };
    let (mut owner, och, _) = open(&r, token(&r, "owner", "l3", &k, signed_in)).await;
    let (status, v) = ask_json(&mut owner, &och, 1, "GET", "/api/remote-sessions").await;
    assert_eq!(status, 200, "{v}");
    assert_eq!(v["remote_input"], true);
    let rows: Vec<(&str, &str, &str, bool, bool)> = v["sessions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| {
            (
                s["role"].as_str().unwrap(),
                s["name"].as_str().unwrap(),
                s["path"].as_str().unwrap(),
                s["open"].as_bool().unwrap(),
                s["closed_ms"].as_u64().is_some_and(|c| c >= s["opened_ms"].as_u64().unwrap()),
            )
        })
        .collect();
    assert_eq!(
        rows,
        [
            ("owner", "bee", "direct", true, false),
            ("editor", "bee", "direct", true, false),
            ("viewer", "bee", "direct", false, true),
        ]
    );
    let sessions = v["sessions"].as_array().unwrap();
    assert_eq!((sessions[0]["sid"].as_str(), sessions[0]["via"].as_str()), (Some("0123456789abcdef"), Some("cli")));
    assert!(sessions[1].get("sid").is_none() && sessions[1].get("via").is_none(), "{v}");
    // The owner at the machine reads the same, and so does the CLI there.
    let here = r.d.get("/api/remote-sessions");
    assert_eq!(here["sessions"].as_array().map(Vec::len), Some(3), "{here}");
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_arugulad"))
        .args(["sharing", "log", "--state-dir"])
        .arg(&r.d.state)
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    let text = String::from_utf8_lossy(&out.stdout);
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 3, "{text}");
    assert!(lines[0].starts_with("bee") && lines[0].contains("owner") && lines[0].contains("open now"), "{text}");
    assert!(lines[0].ends_with(", a CLI sign-in 0123456789abcdef") && lines[1].ends_with("open now"), "{text}");
    assert!(lines[2].contains("viewer") && lines[2].contains(", for "), "{text}");
    drop(editor);
}

// ---------------------------------------------------------------- the CLI

/// The CLI, built next to the daemon (cargo builds only this package's
/// binaries for its tests).
fn cli_bin() -> std::path::PathBuf {
    arugula_testkit::arugula_cli!().to_path_buf()
}

/// What the CLI's control does for these tests.
struct Hub {
    /// The issuer the daemon knows (the rig's control).
    iss: String,
    machine: String,
    port: u16,
    /// The Noise key the directory gives (#994), if it gives one.
    noise: Option<String>,
    certs: Vec<Cert>,
    given: std::sync::atomic::AtomicUsize,
}

/// A hub for the CLI: its directory, the account's devices and machine
/// tokens, for a session's cookie.
async fn hub(h: Hub) -> (String, std::sync::Arc<Hub>) {
    use axum::{
        extract::{Path, State},
        http::{HeaderMap, StatusCode},
        response::{IntoResponse, Response},
        routing::post,
    };
    use std::sync::{Arc, atomic::Ordering};
    fn signed_in(h: &HeaderMap) -> bool {
        h.get("cookie").is_some_and(|c| c == "ilg_session=s3cret")
    }
    async fn directory(State(h): State<Arc<Hub>>, hs: HeaderMap) -> Response {
        if !signed_in(&hs) {
            return StatusCode::UNAUTHORIZED.into_response();
        }
        let mut m = json!({ "id": h.machine, "name": "tokbox", "online": true,
            "urls": [format!("http://127.0.0.1:{}", h.port)] });
        if let Some(n) = &h.noise {
            m["noise"] = json!(n);
        }
        Json(json!({ "daemons": [m] })).into_response()
    }
    async fn devices(State(h): State<Arc<Hub>>) -> Json<Value> {
        Json(json!({ "certs": h.certs, "revocations": [] }))
    }
    async fn token(State(h): State<Arc<Hub>>, hs: HeaderMap, Path(id): Path<String>) -> Response {
        if !signed_in(&hs) {
            return StatusCode::UNAUTHORIZED.into_response();
        }
        if id != h.machine {
            return (StatusCode::NOT_FOUND, Json(json!({ "error": "no such machine" }))).into_response();
        }
        let n = h.given.fetch_add(1, Ordering::SeqCst);
        let t = signed(&h.iss, &id, "owner", &format!("cli-{n}"), &issuer(), |_| {});
        Json(json!({ "token": t, "expires": now() + 300, "role": "owner" })).into_response()
    }
    let h = Arc::new(h);
    let app = Router::new()
        .route("/api/directory", get(directory))
        .route("/api/devices", get(devices))
        .route("/api/machines/{id}/token", post(token))
        .with_state(h.clone());
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let at = format!("http://{}", l.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(l, app).await.unwrap() });
    (at, h)
}

/// `arugula --host tokbox <args>` with the config dir `config`, and no
/// local daemon: what it printed, or why it failed.
async fn cli_at(config: &std::path::Path, args: &[&str]) -> Result<String, String> {
    let (config, args) = (config.to_owned(), args.iter().map(|a| a.to_string()).collect::<Vec<_>>());
    tokio::task::spawn_blocking(move || {
        let o = arugula_testkit::command(cli_bin())
            .arg("--socket")
            .arg(config.join("no-daemon.sock"))
            .args(["--host", "tokbox"])
            .args(&args)
            .env("XDG_CONFIG_HOME", &config)
            .env_remove("ARUGULA_PANE")
            .output()
            .unwrap();
        let (out, err) = (String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
        if o.status.success() { Ok(out.into_owned()) } else { Err(format!("{out}{err}")) }
    })
    .await
    .unwrap()
}

fn config_dir(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("arugula-cli-tokens-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("arugula")).unwrap();
    dir
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// The remote sessions the daemon logged as opened: (by, role).
fn opened(r: &Rig) -> Vec<(String, String)> {
    let log = std::fs::read_to_string(r.d.state.join("remote-sessions.jsonl")).unwrap_or_default();
    log.lines()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .filter(|l| l["event"] == "open")
        .map(|l| (l["by"].as_str().unwrap_or("").to_owned(), l["role"].as_str().unwrap_or("").to_owned()))
        .collect()
}

fn hub_for(r: &Rig, noise: Option<String>) -> Hub {
    Hub {
        iss: r.control.clone(),
        machine: r.daemon.id(),
        port: r.d.port,
        noise,
        certs: r.certs.clone(),
        given: Default::default(),
    }
}

/// #998: a CLI signed in with a session (no key, no certificate) reaches a
/// machine with a machine token in a channel of a key made for it, to the
/// Noise key the directory gives; one token per channel.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_signed_in_cli_reaches_a_machine_with_a_token() {
    let r = rig().await;
    let (at, h) = hub(hub_for(&r, Some(hex(&r.daemon.noise_public)))).await;
    let config = config_dir("session");
    let session = json!({ "url": at, "cookie": "ilg_session=s3cret", "account": "acct-b", "login": "bee" });
    std::fs::write(config.join("arugula/cli-session.json"), session.to_string()).unwrap();
    let out = cli_at(&config, &["--json", "ls"]).await.unwrap();
    let panes: Value = serde_json::from_str(&out).unwrap_or_else(|e| panic!("{e}: {out}"));
    assert!(panes[0]["session"].is_u64(), "{panes}");
    assert_eq!(h.given.load(std::sync::atomic::Ordering::SeqCst), 1);
    r.d.wait_for("the token's session in the log", || opened(&r) == [("token".into(), "owner".into())]);
    let _ = std::fs::remove_dir_all(&config);
}

/// With no Noise key in the directory, the machine's own certificate says
/// it, and a signed-in CLI reaches it with a token.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_signed_in_cli_finds_the_machines_key_in_its_certificate() {
    let r = rig().await;
    let (at, h) = hub(hub_for(&r, None)).await;
    let config = config_dir("certificate");
    let session = json!({ "url": at, "cookie": "ilg_session=s3cret", "account": "acct-b", "login": "bee" });
    std::fs::write(config.join("arugula/cli-session.json"), session.to_string()).unwrap();
    let out = cli_at(&config, &["--json", "ls"]).await.unwrap();
    let panes: Value = serde_json::from_str(&out).unwrap_or_else(|e| panic!("{e}: {out}"));
    assert!(panes[0]["session"].is_u64(), "{panes}");
    assert_eq!(h.given.load(std::sync::atomic::Ordering::SeqCst), 1);
    r.d.wait_for("the token's session in the log", || opened(&r).iter().any(|(b, _)| b == "token"));
    let _ = std::fs::remove_dir_all(&config);
}

/// A CLI that signed in with a device key (`arugula login --device`)
/// isn't logged in: it reaches no machine, asks the hub for no token and
/// says to run `arugula login` again.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_device_login_from_before_says_to_log_in_again() {
    let r = rig().await;
    let (at, h) = hub(hub_for(&r, Some(hex(&r.daemon.noise_public)))).await;
    let config = config_dir("device");
    DeviceKeys::generate().save(&config.join("arugula/cli-key")).unwrap();
    let saved = json!({ "url": at, "cert": r.certs[0], "trust": { "account": "a1", "root": r.root } });
    std::fs::write(config.join("arugula/cli-control.json"), saved.to_string()).unwrap();
    let err = cli_at(&config, &["--json", "ls"]).await.unwrap_err();
    assert!(err.contains("device key") && err.contains("`arugula login` again"), "{err}");
    assert_eq!(h.given.load(std::sync::atomic::Ordering::SeqCst), 0);
    let _ = std::fs::remove_dir_all(&config);
}
