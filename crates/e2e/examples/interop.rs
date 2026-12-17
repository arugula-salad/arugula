//! Rust's half of the browser interop check (`web/e2e-interop.ts`):
//!
//! - `fixtures`: a machine's certificate and its join code, as JSON, for
//!   the TS code to compute the same code (`crates/e2e/fixtures/certs.json`
//!   is one run of it);
//! - `responder ADDR`: a WebSocket daemon stand-in that answers the Noise
//!   handshake (with its clock in message 2, as the daemon does; a machine
//!   token named `spent…` it refuses, as the daemon refuses a used one) and echoes
//!   text and binary messages, and answers requests with their method,
//!   path and body.

use arugula_e2e::{
    Cert, DeviceKeys, Kind,
    cert::join_code,
    channel::{Msg, Refusal, Responder, ResponseHead, Welcome, prologue},
};
use futures_util::{SinkExt, StreamExt};
use tokio_tungstenite::tungstenite::Message;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("fixtures") => {
            let (root, machine) = (DeviceKeys::generate(), DeviceKeys::generate());
            let mut daemon = Cert::new(&machine, "acct", Kind::Daemon, "geek");
            daemon.created = 3;
            daemon.sign_with(&root);
            println!("{}", serde_json::json!({ "daemon": daemon, "joinCode": join_code(&daemon) }));
        }
        Some("responder") => {
            let keys = DeviceKeys::generate();
            let l = tokio::net::TcpListener::bind(args.get(1).map(String::as_str).unwrap_or("127.0.0.1:0")).await?;
            println!("{} {} {}", l.local_addr()?, keys.id(), hex::encode(keys.noise_public));
            loop {
                let (sock, _) = l.accept().await?;
                let keys = DeviceKeys {
                    noise_private: keys.noise_private,
                    noise_public: keys.noise_public,
                    sign: keys.sign.clone(),
                };
                tokio::spawn(async move {
                    let mut ws = tokio_tungstenite::accept_async(sock).await?;
                    let Some(Ok(Message::Binary(m1))) = ws.next().await else { anyhow::bail!("no handshake") };
                    let (r, who, payload) = Responder::read(&keys, &prologue(&keys.id()), &m1)?;
                    // A machine token's hello (aru-141): one named `spent…`
                    // is refused as the daemon refuses a used one.
                    let token = serde_json::from_slice::<serde_json::Value>(&payload)
                        .ok()
                        .and_then(|v| v.get("machine_token").and_then(|t| t.as_str()).map(String::from));
                    if token.as_deref().is_some_and(|t| t.starts_with("spent")) {
                        let no = Refusal { ok: false, refused: "machine-token".into(), message: "already used".into() };
                        let (m2, _) = r.finish(&no.encode())?;
                        ws.send(Message::Binary(m2.into())).await?;
                        ws.close(None).await.ok();
                        return anyhow::Ok(());
                    }
                    let (m2, ch) = r.finish(&Welcome { now: arugula_e2e::now_ms() }.encode())?;
                    ws.send(Message::Binary(m2.into())).await?;
                    while let Some(Ok(Message::Binary(w))) = ws.next().await {
                        let Some(m) = ch.open(&w)? else { continue };
                        let reply = match m {
                            Msg::Request { id, head, body } => Msg::Response {
                                id,
                                head: ResponseHead {
                                    status: 201,
                                    content_type: Some("application/json".into()),
                                    more: false,
                                    headers: Default::default(),
                                },
                                body: serde_json::to_vec(&serde_json::json!({
                                    "method": head.method, "path": head.path, "len": body.len(),
                                    "token": token, "who": hex::encode(who),
                                }))?,
                            },
                            other => other,
                        };
                        for w in ch.seal(&reply)? {
                            ws.send(Message::Binary(w.into())).await?;
                        }
                    }
                    anyhow::Ok(())
                });
            }
        }
        _ => anyhow::bail!("usage: interop fixtures|check|roster|grant|responder [ADDR]"),
    }
    Ok(())
}
