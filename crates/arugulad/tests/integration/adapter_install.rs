//! Arugula #2426: an agent block whose adapter isn't installed installs it
//! as it starts, with the install `arugula setup` runs (`ARUGULA_NPM`: a
//! stand-in npm that "installs" the fake ACP agent), says so on the block,
//! and then starts. An install that fails says why in plain words, and
//! Resume tries again.

// A stand-in npm, a shell script.
#![cfg(unix)]

use crate::agentd::*;

use std::os::unix::fs::PermissionsExt;

use serde_json::{Value, json};

/// npm's `install --prefix DIR name@version`: the fake agent as the
/// package's bin, and its package.json; or, while `fail` is there, npm's
/// failure.
fn fake_npm(dir: &std::path::Path) -> std::path::PathBuf {
    let npm = dir.join("npm");
    let script = format!(
        r#"#!/bin/sh
[ -e '{fail}' ] && {{ echo 'npm error code E404' >&2; echo 'npm error 404 Not Found' >&2; exit 1; }}
while [ $# -gt 0 ]; do case "$1" in --prefix) p=$2; shift 2 ;; install|--*) shift ;; *) pkg=$1; shift ;; esac; done
name=${{pkg%@*}}; bin=${{name##*/}}
mkdir -p "$p/node_modules/.bin" "$p/node_modules/$name"
printf '{{"version": "%s"}}\n' "${{pkg##*@}}" >"$p/node_modules/$name/package.json"
printf '#!/bin/sh\nexec python3 {fake} "$@"\n' >"$p/node_modules/.bin/$bin"
chmod +x "$p/node_modules/.bin/$bin"
echo "added 1 package"
"#,
        fail = dir.join("fail").display(),
        fake = fake(),
    );
    std::fs::write(&npm, script).unwrap();
    std::fs::set_permissions(&npm, std::fs::Permissions::from_mode(0o755)).unwrap();
    npm
}

fn notes(s: &Value) -> Vec<String> {
    entries(s).iter().filter_map(|e| e["text"].as_str().map(str::to_owned)).collect()
}

#[test]
fn a_missing_adapter_is_installed_by_its_start_then_it_starts() {
    let dir = Scratch::new("adapter-install");
    let agents = dir.join("agents");
    let npm = fake_npm(&dir);
    std::fs::write(dir.join("fail"), "").unwrap();
    let d = Daemon::child_env(
        &[],
        &[("ARUGULA_AGENTS_DIR", &agents.display().to_string()), ("ARUGULA_NPM", &npm.display().to_string())],
    );
    let adapter = || {
        d.get("/api/agents/adapters")["adapters"].as_array().unwrap().iter().find(|a| a["kind"] == "claude").cloned()
    };
    let before = adapter().unwrap();
    if before["state"] == "no_node" {
        eprintln!("skipped: no Node 20+ on this machine");
        return;
    }
    assert_eq!(before["state"], "missing", "{before}");

    // npm fails: the block says why, in plain words, with what to do.
    let config = json!({ "agent": "claude", "cwd": d.sessions, "prompt": "hello" });
    let id = d.open_with(json!({ "type": "agent", "config": config }));
    d.wait_for("it to fail", || d.state(id)["status"] == "exited");
    let s = d.state(id);
    let error = s["error"].as_str().unwrap();
    assert!(
        error.starts_with("the agent couldn't start: Claude Code's adapter couldn't be installed (npm install failed: npm error code E404\nnpm error 404 Not Found). Run `arugula setup claude` (or `npm install --prefix "),
        "{error}"
    );
    assert!(error.ends_with("), then start it again"), "{error}");
    assert_eq!(s["adapter"]["state"], "missing", "{s}");
    assert_eq!(s["installing"], false);
    assert!(notes(&s).iter().any(|n| n == "Installing Claude Code's adapter…"), "{s}");

    // Resume: the install runs again, works, and it starts on it.
    std::fs::remove_file(dir.join("fail")).unwrap();
    d.call(id, "resume", json!({}));
    assert_eq!(d.wait(id, "idle"), "done", "{}", d.state(id));
    let s = d.state(id);
    assert!(s["error"].is_null() && s["adapter"].is_null(), "{s}");
    let pinned = before["pinned"].as_str().unwrap();
    let said = notes(&s);
    assert!(said.iter().any(|n| *n == format!("Installed Claude Code's adapter {pinned}")), "{said:?}");
    assert_eq!(s["server"]["name"], "fake-acp", "{s}");
    let after = adapter().unwrap();
    assert_eq!((after["state"].clone(), after["version"].clone()), (json!("installed"), json!(pinned)), "{after}");

    // A second block finds it installed: no install, no note.
    let config = json!({ "agent": "claude", "cwd": d.sessions, "prompt": "again" });
    let two = d.open_with(json!({ "type": "agent", "config": config }));
    assert_eq!(d.wait(two, "idle"), "done", "{}", d.state(two));
    assert!(!notes(&d.state(two)).iter().any(|n| n.starts_with("Install")), "{}", d.state(two));
}
