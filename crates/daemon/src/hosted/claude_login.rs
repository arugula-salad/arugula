//! Sign in with Claude on a hosted box (Arugula #2203): a person with
//! only a browser gets a Claude subscription's token for their project
//! without installing anything. The box runs `claude setup-token` (the
//! template ships Claude Code), which prints a claude.ai link and waits
//! for the code claude.ai shows after the sign-in; the page shows the
//! link, takes the code and hands it here, and this answers the token it
//! printed. The page then sets it as the project's Anthropic key, as a
//! pasted one is set (`PUT /api/projects/{project}/inference-keys/anthropic`),
//! and the egress proxy sends it as a bearer from then on.
//!
//! - **Owners only.** The operations are the owner's (`Access::Owner`): on a
//!   hosted box that's an owner of the project, the one who may set its
//!   keys.
//! - **The token is answered, never kept.** `setup-token` saves nothing
//!   (Claude Code's docs); its config directory is a throwaway one,
//!   removed when the login ends, and its output is never a pane, which
//!   everyone in the project sees.
//! - **One at a time**, gone after [`LIFETIME`]: a new start ends the
//!   last one.
//!
//! Claude Code draws in a terminal, so it runs under `script` with a wide
//! one: the link and the token each stay on one line.

use std::{
    path::PathBuf,
    process::Stdio,
    sync::{Arc, Mutex},
    time::Duration,
};

use arugula_proto::{
    api::{ClaudeLoginCode, ClaudeLoginLink, ClaudeLoginToken, Empty},
    op::ops::{ClaudeLoginCancel, ClaudeLoginFinish, ClaudeLoginStart},
};
use axum::http::StatusCode;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    process::{Child, ChildStdin},
    sync::Mutex as AsyncMutex,
};

use crate::ops::{Cx, Handle, OpError};

/// How long a login waits for its code before it's ended.
pub const LIFETIME: Duration = Duration::from_secs(10 * 60);

/// How long `setup-token` has to print its link.
const LINK_WAIT: Duration = Duration::from_secs(30);

/// How long it has, once given the code, to print the token.
const TOKEN_WAIT: Duration = Duration::from_secs(60);

/// The Claude Code the template installs (`packaging/hosted/Dockerfile`).
const CLAUDE: &str = "claude";

/// The login under way.
struct Login {
    id: u64,
    child: Child,
    stdin: ChildStdin,
    out: Arc<Mutex<Vec<u8>>>,
    dir: PathBuf,
}

impl Drop for Login {
    fn drop(&mut self) {
        let _ = self.child.start_kill();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

static LOGIN: AsyncMutex<Option<Login>> = AsyncMutex::const_new(None);

/// Only on a hosted box.
fn hosted() -> Result<(), OpError> {
    if crate::agent::hosted::gate().is_some() {
        Ok(())
    } else {
        Err(OpError::Status(StatusCode::NOT_FOUND, "Sign in with Claude is a cloud workspace's".into()))
    }
}

/// The link `setup-token` printed: the target of its terminal hyperlink
/// (OSC 8), else the first claude.ai link in its text.
pub fn link_in(out: &[u8]) -> Option<String> {
    let raw = String::from_utf8_lossy(out);
    let osc = regex::Regex::new(r"\x1b\]8;[^;\x07\x1b]*;(https://[^\x07\x1b]+)(?:\x07|\x1b\\)").expect("a regex");
    if let Some(u) = osc.captures_iter(&raw).map(|c| c[1].to_owned()).find(|u| is_signin(u)) {
        return Some(u);
    }
    let text = arugula_mux::osc::strip(out);
    let plain = regex::Regex::new(r"https://[^\s\x07\x1b]+").expect("a regex");
    plain.find_iter(&text).map(|m| m.as_str().to_owned()).find(|u| is_signin(u))
}

/// A sign-in link of Claude's own: never one to anywhere else.
fn is_signin(u: &str) -> bool {
    ["https://claude.ai/", "https://claude.com/", "https://platform.claude.com/", "https://console.anthropic.com/"]
        .iter()
        .any(|p| u.starts_with(p))
}

/// The token `setup-token` printed, once it has.
pub fn token_in(out: &[u8]) -> Option<String> {
    let text = arugula_mux::osc::strip(out);
    let re = regex::Regex::new(r"sk-ant-oat[0-9]*-[A-Za-z0-9_-]{20,}").expect("a regex");
    re.find(&text).map(|m| m.as_str().to_owned())
}

/// The last thing it said, for a login that ended with no token: its last
/// lines, never a token.
fn last_words(out: &[u8]) -> String {
    let text = arugula_mux::osc::strip(out);
    let lines: Vec<&str> = text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.contains("sk-ant-")).collect();
    lines[lines.len().saturating_sub(2)..].join(" ")
}

/// `claude setup-token` in a terminal 1000 columns wide, under `script`.
fn command(claude: &str, dir: &std::path::Path) -> tokio::process::Command {
    let inner = format!("stty cols 1000 rows 50 2>/dev/null; exec {claude} setup-token");
    let mut c = tokio::process::Command::new("script");
    if cfg!(target_os = "linux") {
        c.args(["-qfec", &inner, "/dev/null"]);
    } else {
        c.args(["-q", "/dev/null", "sh", "-c", &inner]);
    }
    c.env_clear();
    for k in [
        "PATH",
        "NODE_EXTRA_CA_CERTS",
        "HTTPS_PROXY",
        "HTTP_PROXY",
        "NO_PROXY",
        "https_proxy",
        "http_proxy",
        "no_proxy",
    ] {
        if let Some(v) = std::env::var_os(k) {
            c.env(k, v);
        }
    }
    c.env("HOME", dir)
        .env("CLAUDE_CONFIG_DIR", dir)
        .env("TERM", "xterm-256color")
        .env("LANG", "C.UTF-8")
        .env("DISABLE_AUTOUPDATER", "1")
        .env("BROWSER", "true")
        .current_dir(dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    crate::agent::hosted::unprotect_oom(&mut c);
    c
}

/// Start a login with `claude`: its link, once printed.
pub async fn start_with(claude: &str) -> Result<String, String> {
    let dir = std::env::temp_dir().join(format!("arugula-claude-login-{:016x}", rand_id()));
    std::fs::create_dir(&dir).map_err(|e| format!("couldn't make the login's directory: {e}"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700));
    }
    let mut child = match command(claude, &dir).spawn() {
        Ok(c) => c,
        Err(e) => {
            let _ = std::fs::remove_dir_all(&dir);
            return Err(format!("couldn't start Claude Code's sign-in: {e}"));
        }
    };
    let stdin = child.stdin.take().expect("piped");
    let mut stdout = child.stdout.take().expect("piped");
    let out = Arc::new(Mutex::new(Vec::new()));
    let o = out.clone();
    tokio::spawn(async move {
        let mut buf = [0u8; 4096];
        while let Ok(n) = stdout.read(&mut buf).await {
            if n == 0 {
                break;
            }
            o.lock().expect("lock").extend_from_slice(&buf[..n]);
        }
    });
    let id = rand_id();
    let mut login = Login { id, child, stdin, out, dir };
    let deadline = tokio::time::Instant::now() + LINK_WAIT;
    let url = loop {
        let found = link_in(&snapshot(&login.out, 0));
        if let Some(u) = found {
            break u;
        }
        if login.child.try_wait().ok().flatten().is_some() || tokio::time::Instant::now() >= deadline {
            let said = last_words(&snapshot(&login.out, 0));
            return Err(if said.is_empty() {
                "Claude Code's sign-in didn't give a link".into()
            } else {
                format!("Claude Code's sign-in didn't give a link: {said}")
            });
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    };
    *LOGIN.lock().await = Some(login);
    // Ended if nobody finishes it.
    tokio::spawn(async move {
        tokio::time::sleep(LIFETIME).await;
        let mut l = LOGIN.lock().await;
        if l.as_ref().is_some_and(|l| l.id == id) {
            *l = None;
        }
    });
    Ok(url)
}

/// Give the login its code: the token it prints.
pub async fn finish(code: &str) -> Result<String, String> {
    let code = code.trim();
    if code.is_empty() || code.len() > 2048 || code.chars().any(char::is_control) {
        return Err("That isn't a code from claude.ai: paste the code it shows after you sign in.".into());
    }
    // Taken: it ends with this answer, a token or not.
    let Some(mut login) = LOGIN.lock().await.take() else {
        return Err("No sign-in is waiting (it ends after 10 minutes): start again.".into());
    };
    let seen = snapshot(&login.out, 0).len();
    login
        .stdin
        .write_all(format!("{code}\r").as_bytes())
        .await
        .map_err(|e| format!("couldn't give it the code: {e}"))?;
    let _ = login.stdin.flush().await;
    let deadline = tokio::time::Instant::now() + TOKEN_WAIT;
    loop {
        let found = token_in(&snapshot(&login.out, seen));
        if let Some(t) = found {
            // Its whole line may still be coming: wait a beat, then read it again.
            tokio::time::sleep(Duration::from_millis(300)).await;
            return Ok(token_in(&snapshot(&login.out, seen)).unwrap_or(t));
        }
        let ended = login.child.try_wait().ok().flatten().is_some();
        if ended || tokio::time::Instant::now() >= deadline {
            // Its last output may still be in the pipe.
            tokio::time::sleep(Duration::from_millis(200)).await;
            let out = snapshot(&login.out, seen);
            if let Some(t) = token_in(&out) {
                return Ok(t);
            }
            let said = last_words(&out);
            return Err(if said.is_empty() {
                "claude.ai didn't take that code: start again.".into()
            } else {
                format!("claude.ai didn't take that code ({said}): start again.")
            });
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

/// What it has printed since `from`.
fn snapshot(out: &Mutex<Vec<u8>>, from: usize) -> Vec<u8> {
    out.lock().expect("lock").get(from..).unwrap_or_default().to_vec()
}

/// End the login under way, if any.
pub async fn cancel() {
    *LOGIN.lock().await = None;
}

fn rand_id() -> u64 {
    let mut b = [0u8; 8];
    let _ = getrandom::fill(&mut b);
    u64::from_le_bytes(b)
}

/// Start one: its link (`ClaudeLoginStart`).
impl Handle for ClaudeLoginStart {
    async fn handle(_: &Cx<'_>, _: (), _: Empty) -> Result<ClaudeLoginLink, OpError> {
        hosted()?;
        start_with(CLAUDE)
            .await
            .map(|url| ClaudeLoginLink { url })
            .map_err(|e| OpError::Status(StatusCode::BAD_GATEWAY, e))
    }
}

/// Its code: the token (`ClaudeLoginFinish`).
impl Handle for ClaudeLoginFinish {
    async fn handle(_: &Cx<'_>, _: (), c: ClaudeLoginCode) -> Result<ClaudeLoginToken, OpError> {
        hosted()?;
        finish(&c.code)
            .await
            .map(|token| ClaudeLoginToken { token })
            .map_err(|e| OpError::Status(StatusCode::BAD_REQUEST, e))
    }
}

/// End it (`ClaudeLoginCancel`).
impl Handle for ClaudeLoginCancel {
    async fn handle(_: &Cx<'_>, _: (), _: Empty) -> Result<Empty, OpError> {
        hosted()?;
        cancel().await;
        Ok(Empty {})
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A token's shape, made up: never a real one.
    const FAKE: &str = "sk-ant-oat01-FAKEfakeFAKEfakeFAKEfakeFAKEfake_-0123456789AA";

    #[test]
    fn the_link_is_its_hyperlinks_target() {
        let out = b"Browser didn't open? Use the url below\r\n\x1b]8;id=a1;https://claude.ai/oauth/authorize?code=true&state=x\x07https://claude.ai/oauth/auth\r\norize?code=true&state=x\x1b]8;;\x07\r\nPaste code here if prompted >";
        assert_eq!(link_in(out).as_deref(), Some("https://claude.ai/oauth/authorize?code=true&state=x"));
    }

    #[test]
    fn else_the_first_claude_link_in_its_text() {
        let out = b"see https://example.com/x then \x1b[1mhttps://claude.ai/oauth/authorize?a=1\x1b[0m\r\n";
        assert_eq!(link_in(out).as_deref(), Some("https://claude.ai/oauth/authorize?a=1"));
        assert_eq!(link_in(b"https://evil.example/claude.ai/oauth"), None, "only Claude's own sign-in");
    }

    #[test]
    fn the_token_through_its_colours() {
        let out = format!(
            "\x1b[32mLong-lived authentication token created\x1b[0m\r\n\x1b[1m{FAKE}\x1b[0m\r\nStore this token"
        );
        assert_eq!(token_in(out.as_bytes()).as_deref(), Some(FAKE));
        assert_eq!(token_in(b"sk-ant-api03-notasubscription"), None);
    }

    #[test]
    fn last_words_never_say_a_token() {
        let out = format!("one\r\n{FAKE}\r\nOAuth error: invalid code\r\n");
        assert_eq!(last_words(out.as_bytes()), "one OAuth error: invalid code");
    }

    /// A stand-in for `claude setup-token`: its link, then the token for
    /// the code `good`, else an error.
    #[cfg(unix)]
    fn fake_claude(dir: &std::path::Path) -> String {
        use std::os::unix::fs::PermissionsExt;
        let p = dir.join("claude");
        let script = format!(
            "#!/bin/sh\n\
             [ \"$1\" = setup-token ] || exit 2\n\
             [ -z \"$ANTHROPIC_API_KEY\" ] || {{ echo leaked; exit 3; }}\n\
             printf 'Welcome\\r\\n\\033]8;id=1;https://claude.ai/oauth/authorize?x=1\\007https://claude.ai/oauth/authorize?x=1\\033]8;;\\007\\r\\nPaste code here if prompted > '\n\
             read code\n\
             case \"$code\" in good*) printf '\\r\\nYour OAuth token (valid for 1 year):\\r\\n\\033[1m{FAKE}\\033[0m\\r\\n' ;; \
             *) printf '\\r\\nOAuth error: Invalid code\\r\\n'; exit 1 ;; esac\n"
        );
        std::fs::write(&p, script).unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        p.to_string_lossy().into_owned()
    }

    /// The whole login against the stand-in, in a real terminal: its link,
    /// then the token for a good code; a bad code's error; and the
    /// directory it ran in gone after. One test, as the login is the
    /// daemon's one.
    #[cfg(unix)]
    #[tokio::test]
    async fn a_login_answers_its_link_then_its_token() {
        // Every log line while it runs, at every level: the token is in none.
        let logs = Logs::default();
        let sub = tracing_subscriber::fmt()
            .with_max_level(tracing::Level::TRACE)
            .with_writer(logs.clone())
            .with_ansi(false)
            .finish();
        let _logs = tracing::subscriber::set_default(sub);
        let dir = std::env::temp_dir().join(format!("arugula-claude-login-test-{:016x}", rand_id()));
        std::fs::create_dir_all(&dir).unwrap();
        let claude = fake_claude(&dir);
        // SAFETY: tests here don't read it.
        unsafe { std::env::set_var("ANTHROPIC_API_KEY", "the daemon's") };
        let url = start_with(&claude).await.unwrap();
        assert_eq!(url, "https://claude.ai/oauth/authorize?x=1");
        let ran_in = LOGIN.lock().await.as_ref().unwrap().dir.clone();
        assert!(ran_in.exists());
        assert_eq!(finish("good-code").await.unwrap(), FAKE);
        assert!(!ran_in.exists(), "its directory goes with it");
        assert!(finish("good-code").await.unwrap_err().contains("No sign-in is waiting"));

        start_with(&claude).await.unwrap();
        let e = finish("bad").await.unwrap_err();
        assert!(e.contains("Invalid code"), "{e}");
        assert!(finish("\u{1b}[A").await.is_err(), "no control characters typed in");

        // Ended while it waits for its code: its terminal goes, and Claude
        // Code with it.
        start_with(&claude).await.unwrap();
        cancel().await;
        assert!(LOGIN.lock().await.is_none());
        let mut gone = false;
        for _ in 0..50 {
            let ps = std::process::Command::new("pgrep").args(["-f", &claude]).output().unwrap();
            if ps.stdout.is_empty() {
                gone = true;
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        assert!(gone, "nothing of the login outlives it");
        let _ = std::fs::remove_dir_all(&dir);
        assert!(!logs.text().contains("sk-ant-"), "a token in the logs: {}", logs.text());
    }

    /// What was logged, kept: for the login test, which needs a Unix
    /// terminal.
    #[cfg(unix)]
    #[derive(Clone, Default)]
    struct Logs(Arc<Mutex<Vec<u8>>>);

    #[cfg(unix)]
    impl Logs {
        fn text(&self) -> String {
            String::from_utf8_lossy(&self.0.lock().unwrap()).into_owned()
        }
    }

    #[cfg(unix)]
    impl std::io::Write for Logs {
        fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(b);
            Ok(b.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    #[cfg(unix)]
    impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for Logs {
        type Writer = Logs;
        fn make_writer(&'a self) -> Logs {
            self.clone()
        }
    }
}
