//! What the two file reads `arugula hooks install` lets agents make with no
//! prompt, MCP's `read_file` and `arugula fs`, never serve, through each
//! one's real way in (`arugula mcp` as Claude Code starts it, and the CLI):
//! people's logins and keys, the config directory (the CLI's login, under
//! a custom `$XDG_CONFIG_HOME` and its old name too), and the daemon's
//! state directory (a custom `--state-dir`), whether asked for by path,
//! with `..`, through a link, or in another case where the disk ignores it.
//! The list is pinned here: an entry taken out of `fs::CREDENTIALS` fails.

// Over the daemon's Unix socket; Windows gets its named pipe in M56 (#219).
#![cfg(unix)]

use std::{os::unix::fs::symlink, path::Path, process::Output};

use rmcp::{ServiceExt, model::CallToolRequestParams, transport::TokioChildProcess};
use serde_json::json;

use crate::agentd::Daemon;

/// A file in each of `fs::CREDENTIALS`' places, from the home directory.
const LOGINS: &[&str] = &[
    ".ssh/id_ed25519",
    ".gnupg/private-keys-v1.d/k.key",
    ".aws/credentials",
    ".azure/msal_token_cache.json",
    ".kube/config",
    ".docker/config.json",
    ".netrc",
    ".git-credentials",
    ".config/git/credentials",
    ".config/gh/hosts.yml",
    ".config/gcloud/credentials.db",
    ".config/hub",
    ".claude/.credentials.json",
    ".claude.json",
    ".codex/auth.json",
    ".npmrc",
    ".pypirc",
    ".cargo/credentials.toml",
    ".cargo/credentials",
    ".fly/config.yml",
    ".local/share/keyrings/login.keyring",
    ".password-store/bank.gpg",
];

/// In the config directory (`$XDG_CONFIG_HOME`, outside the home here).
const CONFIG: &[&str] = &[
    "arugula/cli-key",
    "arugula/cli-session.json",
    "arugula/cli-control.json",
    "arugula/anthropic-key",
    "arugula/claude-oauth-token",
    "arugula/loam-key",
    // The old name, where both are directories.
    "illogical/cli-key",
    // A login `$XDG_CONFIG_HOME` moves out of `~/.config`.
    "gh/hosts.yml",
];

fn write(path: &Path) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, "secret\n").unwrap();
}

/// `arugula fs ARGS` from `cwd`, as an agent's shell runs it.
fn fs(d: &Daemon, env: &[(&str, &Path)], cwd: &Path, args: &[&str]) -> Output {
    let mut c = arugula_testkit::command(arugula_testkit::arugula_cli!());
    c.arg("--socket").arg(d.sock()).arg("fs").args(args).current_dir(cwd).env_remove("ARUGULA_PANE");
    for (k, v) in env {
        c.env(k, v);
    }
    c.output().unwrap()
}

/// `read_file`'s error, or `None` if it read the file.
async fn read_file(s: &rmcp::service::RunningService<rmcp::RoleClient, ()>, path: &str) -> Option<String> {
    let args = json!({ "path": path }).as_object().cloned().unwrap();
    let r = s.call_tool(CallToolRequestParams::new("read_file").with_arguments(args)).await.unwrap();
    (r.is_error == Some(true)).then(|| r.content.iter().filter_map(|c| c.as_text().map(|t| t.text.clone())).collect())
}

#[tokio::test(flavor = "multi_thread")]
async fn read_file_and_arugula_fs_refuse_logins_keys_and_state() {
    let root = std::env::temp_dir().join(format!("ilg-reads-refused-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    // Physical paths: on macOS the temp dir is under /var, a link.
    let root = root.canonicalize().unwrap();
    let (home, xdg) = (root.join("home"), root.join("xdg"));
    for f in LOGINS.iter().chain([&".claude-two/.credentials.json"]) {
        write(&home.join(f));
    }
    for f in CONFIG {
        write(&xdg.join(f));
    }
    std::fs::write(home.join(".claude/settings.json"), "{}\n").unwrap();
    std::fs::create_dir_all(home.join("proj")).unwrap();
    std::fs::write(home.join("proj/notes.txt"), "mine\n").unwrap();
    let env: [(&str, &Path); 2] = [("HOME", &home), ("XDG_CONFIG_HOME", &xdg)];
    let d = Daemon::child_env(&[], &[("HOME", home.to_str().unwrap()), ("XDG_CONFIG_HOME", xdg.to_str().unwrap())]);
    let state = d.state.canonicalize().unwrap();
    assert!(state.join("daemon-id").is_file() && state.join("local-token").is_file());
    // Links an agent could plant in its project.
    let proj = home.join("proj");
    symlink(home.join(".ssh"), proj.join("keys")).unwrap();
    symlink(xdg.join("arugula"), proj.join("cfg")).unwrap();
    symlink(xdg.join("arugula/cli-key"), proj.join("key")).unwrap();
    symlink(&state, proj.join("st")).unwrap();

    let (h, x, st) = (home.display(), xdg.display(), state.display());
    let mut refused: Vec<String> = LOGINS.iter().map(|f| format!("~/{f}")).collect();
    refused.extend(CONFIG.iter().map(|f| format!("{x}/{f}")));
    refused.extend([
        format!("{h}/.ssh/id_ed25519"),
        "~/.claude-two/.credentials.json".into(),
        format!("{st}/daemon-id"),
        format!("{st}/local-token"),
        format!("{h}/proj/../.ssh/id_ed25519"),
        format!("{x}/arugula/./cli-session.json"),
        format!("{x}/gh/../arugula/cli-key"),
        format!("{h}/proj/keys/id_ed25519"),
        format!("{h}/proj/cfg/cli-session.json"),
        format!("{h}/proj/key"),
        format!("{h}/proj/st/daemon-id"),
    ]);
    // Another case: the same files where the disk ignores case (macOS),
    // none here otherwise.
    let other_case = ["~/.SSH/id_ed25519".to_owned(), format!("{x}/ARUGULA/cli-key"), format!("{st}/DAEMON-ID")];
    let folds = home.join(".SSH").exists();

    // MCP's read_file, through `arugula mcp` as Claude Code starts it.
    let mut cmd = tokio::process::Command::new(arugula_testkit::arugula_cli!());
    arugula_testkit::scrub_env(cmd.as_std_mut());
    cmd.arg("--socket").arg(d.sock()).arg("mcp").env_remove("ARUGULA_PANE").current_dir(&proj);
    for (k, v) in env {
        cmd.env(k, v);
    }
    let s = ().serve(TokioChildProcess::new(cmd).unwrap()).await.unwrap();
    assert_eq!(read_file(&s, "~/proj/notes.txt").await, None, "the rest of the home directory reads");
    assert_eq!(read_file(&s, "~/.claude/settings.json").await, None, "and the rest of ~/.claude");
    for p in &refused {
        let why = read_file(&s, p).await.unwrap_or_else(|| panic!("read_file read {p}"));
        assert!(why.contains("aren't served"), "{p}: {why}");
    }
    for p in &other_case {
        let why = read_file(&s, p).await.unwrap_or_else(|| panic!("read_file read {p}"));
        assert!(why.contains("aren't served") || !folds && why.contains("no such file"), "{p}: {why}");
    }
    s.cancel().await.unwrap();

    // `arugula fs`: cat, ls and stat, by path and relative to where the
    // agent's shell is.
    let ok = fs(&d, &env, &proj, &["cat", "notes.txt"]);
    assert!(ok.status.success(), "{}", String::from_utf8_lossy(&ok.stderr));
    assert_eq!(String::from_utf8_lossy(&ok.stdout), "mine\n");
    let check = |args: &[&str], missing_ok: bool| {
        let out = fs(&d, &env, &proj, args);
        let (said, err) = (String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
        assert!(!out.status.success() && said.is_empty(), "{args:?} was served: {said}");
        assert!(err.contains("aren't served") || missing_ok && err.contains("no such file"), "{args:?}: {err}");
    };
    let relative = ["../.ssh/id_ed25519", "keys/id_ed25519", "key", "cfg/cli-key", "st/daemon-id"];
    for p in refused.iter().map(String::as_str).chain(relative) {
        check(&["cat", p], false);
    }
    let (cfg, old) = (format!("{x}/arugula"), format!("{x}/illogical"));
    let st = st.to_string();
    for p in ["~/.ssh", "~/.aws", "~/.config/gh", "keys", "cfg", "st", &cfg, &old, &st] {
        check(&["ls", p], false);
        check(&["stat", p], false);
    }
    for p in &other_case {
        check(&["cat", p], !folds);
    }
    drop(d);
    let _ = std::fs::remove_dir_all(&root);
}
