//! A stop as soon as the daemon answers on its socket, before its last
//! select first polls, still saves (#2034): it listens for its signals
//! before anything is served. Before, SIGTERM's default killed it there,
//! unsaved. `ARUGULA_SERVE_PAUSE_MS` (debug builds) holds it in between.

// SIGTERM, over the daemon's Unix socket.
#![cfg(unix)]

use std::time::{SystemTime, UNIX_EPOCH};

use arugula_testkit::arugulad;
use serde_json::{Value, json};

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis() as u64
}

#[test]
fn a_stop_before_it_first_waits_for_one_still_saves() {
    let mut d = arugulad!("earlystop").no_provider().no_tailscale().env("ARUGULA_SERVE_PAUSE_MS", "5000").start();
    let cwd = std::env::temp_dir().display().to_string();
    let pane = d.post("/api/run", json!({ "cwd": cwd }))["pane"].as_u64().unwrap();
    let stopped = now_ms();
    d.stop();
    let text = std::fs::read_to_string(d.state.join("layout.json")).unwrap_or_default();
    let layout: Value = serde_json::from_str(&text).unwrap_or_default();
    assert!(layout["saved_at_ms"].as_u64().is_some_and(|at| at >= stopped), "saved at the stop: {text}");
    assert!(layout["panes"].get(pane.to_string()).is_some(), "with its pane: {text}");
}
