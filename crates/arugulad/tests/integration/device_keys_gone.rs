//! Device keys gone (Arugula #2308): a machine that pinned its account's
//! root before loads joined on control's word, and from then on a channel
//! gets in with control's machine token (a person's, or another machine's)
//! or a read-only link's key, never with a device's key alone: not the
//! account's own browser, not another of its machines, and not a block's
//! grant one of its devices signed.

// Over the daemon's Unix socket; Windows gets its named pipe in M56 (#219).
#![cfg(unix)]

use std::time::Duration;

use arugula_control_wire::machine_token::{TokenHello, USE};
use arugula_e2e::{
    Cert, DeviceKeys, Kind,
    block::{Answer, Grant, Hello, Refused},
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
    SigningKey::from_bytes(&[43; 32])
}

/// A control that publishes the issuer's key and still sends the
/// account's certificates, as one from before the deletion does.
async fn fake_control(certs: Vec<Cert>) -> String {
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
        .route("/api/daemon/access", axum::routing::post(|| async { Json(json!({})) }));
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let at = format!("http://{}", l.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(l, app).await.unwrap() });
    at
}

struct Rig {
    d: Daemon,
    daemon: DeviceKeys,
    control: String,
    /// The account's root device: its browser.
    browser: DeviceKeys,
    /// Another of the account's machines, its certificate signed by the root.
    other: DeviceKeys,
}

/// A machine whose `control.json` pinned its account's root, as every code
/// join saved before Arugula #2308, with the account's browser and another
/// of its machines among the certificates it held.
async fn rig() -> Rig {
    let browser = DeviceKeys::generate();
    let mut root = Cert::new(&browser, "a1", Kind::Browser, "laptop");
    root.sign_with(&browser);
    let other = DeviceKeys::generate();
    let mut other_cert = Cert::new(&other, "a1", Kind::Daemon, "other");
    other_cert.sign_with(&browser);
    let mut d = arugulad!("device-keys-gone")
        .no_provider()
        .no_tailscale()
        .args(["--direct-url", "http://127.0.0.1:0"])
        .wait_secs(30)
        .start();
    let daemon = DeviceKeys::load_or_create(&d.state.join("daemon.key")).unwrap();
    let mut cert = Cert::new(&daemon, "a1", Kind::Daemon, "test");
    cert.sign_with(&browser);
    let certs = vec![root, other_cert, cert.clone()];
    let control = fake_control(certs.clone()).await;
    let saved = json!({
        "url": control,
        "trust": { "account": "a1", "root": browser.id() },
        "cert": cert,
        "certs": certs,
        "login": "me",
    });
    std::fs::write(d.state.join("control.json"), saved.to_string()).unwrap();
    d.stop();
    d.start();
    d.wait_for("joined", || d.get("/api/host")["control_state"]["state"] == "joined");
    d.wait_for("a session", || d.get("/api/panes")[0]["session"].is_u64());
    Rig { d, daemon, control, browser, other }
}

fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs()
}

/// A token from the hub for this machine, with `edit` applied to its claims.
fn token(r: &Rig, role: &str, jti: &str, edit: impl FnOnce(&mut Value)) -> String {
    let mut claims = json!({
        "iss": r.control, "sub": "a1", "aud": r.daemon.id(), "use": USE, "role": role,
        "name": "me", "iat": now(), "exp": now() + 300, "jti": jti,
    });
    edit(&mut claims);
    let h = b64(&serde_json::to_vec(&json!({ "alg": "EdDSA", "typ": "JWT", "kid": "k1" })).unwrap());
    let p = b64(&serde_json::to_vec(&claims).unwrap());
    let s = b64(&issuer().sign(format!("{h}.{p}").as_bytes()).to_bytes());
    format!("{h}.{p}.{s}")
}

/// A channel at `/e2e` with `key` and `payload` in message 1: the socket,
/// the channel, and what message 2 said.
async fn open(r: &Rig, key: &DeviceKeys, payload: &[u8]) -> (Ws, Channel, Vec<u8>) {
    let (mut ws, _) = tokio_tungstenite::connect_async(format!("ws://127.0.0.1:{}/e2e", r.d.port)).await.unwrap();
    let (init, m1) = Initiator::start_with(key, &r.daemon.noise_public, &prologue(&r.daemon.id()), payload).unwrap();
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

/// [`open`] with a machine token, on a key made for the channel.
async fn open_token(r: &Rig, token: String) -> (Ws, Channel, Vec<u8>) {
    open(r, &DeviceKeys::generate(), &TokenHello { machine_token: token }.encode()).await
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

/// One request over the channel: its status.
async fn ask(ws: &mut Ws, ch: &Channel, id: u32, path: &str) -> u16 {
    let head = RequestHead {
        method: "GET".into(),
        path: path.into(),
        content_type: None,
        stream: false,
        headers: Default::default(),
    };
    for w in ch.seal(&Msg::Request { id, head, body: vec![] }).unwrap() {
        ws.send(Message::Binary(w.into())).await.unwrap();
    }
    loop {
        let m = tokio::time::timeout(Duration::from_secs(10), ws.next()).await.expect("an answer");
        let Some(Ok(Message::Binary(w))) = m else { panic!("closed before answering {path}") };
        if let Some(Msg::Response { id: got, head, .. }) = ch.open(&w).unwrap()
            && got == id
        {
            return head.status;
        }
    }
}

/// A person's token and another machine's get in as their roles say, and
/// a read-only link's key as a viewer; the account's own browser, another
/// of its machines and a block's grant its browser signed don't, though the
/// machine held their certificates, pinned under its root.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn only_tokens_and_links_get_in_never_a_devices_key() {
    let r = rig().await;
    let host = r.d.get("/api/host");
    assert_eq!(host["control_state"]["state"], "joined", "{host}");

    // The person: the owner, who lists the links.
    let (mut ws, ch, said) = open_token(&r, token(&r, "owner", "t1", |_| {})).await;
    assert!(refused(&said).is_none(), "the owner's token");
    assert_eq!(ask(&mut ws, &ch, 1, "/api/links").await, 200);

    // Another machine of the account, by its token (Arugula #1002): the
    // agents here and nothing else.
    let other = token(&r, "agents", "t2", |c| c["from"] = r.other.id().into());
    let (mut ws, ch, said) = open_token(&r, other).await;
    assert!(refused(&said).is_none(), "another machine's token");
    assert_eq!(ask(&mut ws, &ch, 1, "/api/panes").await, 403);
    assert_ne!(ask(&mut ws, &ch, 2, "/api/a2a/agents").await, 403);

    // A read-only link's key: a viewer of its session.
    let session = r.d.get("/api/panes")[0]["session"].as_u64().unwrap();
    let link = DeviceKeys::generate();
    r.d.post("/api/links", json!({ "session": session, "key": hex::encode(link.noise_public), "ttl_secs": 3600 }));
    let (mut ws, ch, said) = open(&r, &link, &[]).await;
    assert!(refused(&said).is_none(), "a link's key");
    assert_eq!(ask(&mut ws, &ch, 1, "/api/links").await, 403);

    // Device keys: the account's browser (its root) and another of its
    // machines, which got in as the owner and for the agents before.
    for (who, key) in [("the account's browser", &r.browser), ("another of its machines", &r.other)] {
        let (_, _, said) = open(&r, key, &[]).await;
        let refusal = refused(&said).unwrap_or_else(|| panic!("{who} got in by its device key"));
        assert_eq!(refusal.refused, "unknown-device", "{who}");
    }

    // A block's grant the browser signed: refused, whatever the block.
    let key = DeviceKeys::generate();
    let hello = Hello { grant: Grant::new(&r.browser, &r.daemon.id(), "1", &key.noise_public, now() * 1000 + 60_000) };
    let (_, _, said) = open(&r, &key, &hello.encode()).await;
    assert_eq!(Answer::decode(&said), Err(Refused::Untrusted));
}
