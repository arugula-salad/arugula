//! A failed turn says so in the rooms it was answering (Arugula #1822).
//!
//! A session that answers a room (the chief of staff in its staff room, a
//! board's lead in its channel, an agent mentioned in a thread) takes each
//! post as a tagged follow-up ([`crate::agent_mentions`]). When the turn
//! that took it ends on an error (Claude Code's `StopFailure` hook in a
//! terminal, or an agent block's `session/prompt` answered with one: an
//! API, auth or credit error), the mux tells [`Followups::failed`], once
//! for a streak of failed turns. This posts one line in each room (in the
//! thread, for a reply) as the machine's agent, with the session's name,
//! its conversation and its pane, so the session isn't told its own line.
//!
//! The line says what went wrong in plain words and what to do (Arugula
//! #2365), for the errors it knows ([`Cause`]): "Chief of staff (Goblin
//! Trading) couldn't answer: Claude Code on basil is signed out." An error
//! it doesn't know is said as it came, with "Open its pane". Its chip opens
//! the session's pane, or for a sign-out a terminal on the machine with
//! [`SIGN_IN`] typed in, not run: every Claude agent on the machine shares
//! that login, so one sign-in mends them all. [`words`] has every word a
//! person reads.
//!
//! [`Followups::failed`]: arugula_mux::mux::Followups::failed

use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use arugula_control_wire::{chat::agent_messages, sessions::legacy_character};
use arugula_proto::{PaneId, api::RunRequest};
use serde_json::{Value, json};
use tracing::{info, warn};

use crate::{
    agent_mentions::MentionTag,
    mux::{Api, Cmd},
    server::App,
};

/// The longest error a line says, in characters.
const WHY_MAX: usize = 200;

/// What a sign-in terminal has typed in: Claude Code's own sign-in, which
/// every Claude agent on the machine shares.
pub const SIGN_IN: &str = "claude auth login";

/// How long a sign-in terminal is the one to send people to again: other
/// agents on the machine fail on the same sign-out at about the same time,
/// and each line's chip opens the one terminal. After this a new one is
/// opened, as the old one may hold anything by then.
const SIGN_IN_FRESH: Duration = Duration::from_secs(10 * 60);

/// How long a new terminal's shell has to show its prompt before the
/// command is typed in anyway.
const PROMPT_WAIT: Duration = Duration::from_secs(10);

/// A turn that took room mentions failed, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Failed {
    pub pane: PaneId,
    pub tags: Vec<MentionTag>,
    pub why: String,
}

/// What went wrong, as far as the error says.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Cause {
    /// Claude Code's sign-in expired or was refused: ACP's "Authentication
    /// required", "OAuth session expired", a 401, "Please run /login".
    SignedOut,
    /// The account's credit ran out.
    NoCredit,
    /// A rate or usage limit, and when it resets if the error says.
    RateLimited { resets: Option<String> },
    /// The API is overloaded (a 529).
    Overloaded,
    /// Anything else: the error is said as it came.
    Unknown,
}

/// What the line's chip opens for the person, besides the session's pane.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Fix {
    /// The session's pane.
    Pane,
    /// A terminal on the machine with [`SIGN_IN`] typed in.
    SignIn,
    /// A cloud workspace: its Claude key is the project's, set from the
    /// workspace's page (Arugula #2203), not in a terminal.
    Hosted,
}

/// The cause an error names. The words are Claude Code's and the API's,
/// and a `StopFailure` hook's kind of error in words (`authentication
/// failed`, `billing error`, `rate limit`).
fn cause(why: &str) -> Cause {
    let w = why.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|x| w.contains(x));
    if has(&[
        "authentication required",
        "authentication failed",
        "authentication_failed",
        "failed to authenticate",
        "/login",
        "not logged in",
        "invalid api key",
        "oauth token has expired",
        "oauth session expired",
        "token has been revoked",
    ]) || code(&w, "401")
    {
        Cause::SignedOut
    } else if has(&["credit balance", "billing error", "billing_error", "insufficient credit", "out of credit"]) {
        Cause::NoCredit
    } else if has(&["rate limit", "rate_limit", "usage limit", "limit reached", "too many requests"]) || code(&w, "429")
    {
        Cause::RateLimited { resets: resets(why) }
    } else if has(&["overloaded"]) || code(&w, "529") {
        Cause::Overloaded
    } else {
        Cause::Unknown
    }
}

/// Whether `w` has the status code `c` as a number of its own, not inside
/// a longer one.
fn code(w: &str, c: &str) -> bool {
    w.match_indices(c).any(|(i, _)| {
        let before = w[..i].chars().next_back();
        let after = w[i + c.len()..].chars().next();
        !before.is_some_and(|b| b.is_ascii_alphanumeric()) && !after.is_some_and(|a| a.is_ascii_alphanumeric())
    })
}

/// When a limit resets, as Claude Code says it ("5-hour limit reached ∙
/// resets 3pm (Europe/London)"): what follows "resets", to the end of its
/// line, short.
fn resets(why: &str) -> Option<String> {
    let at = why.to_lowercase().find("resets ")?;
    let rest = why[at + "resets ".len()..].lines().next()?;
    let rest = rest.trim().trim_end_matches(['.', ',', ';']).trim();
    (!rest.is_empty() && rest.chars().count() <= 60).then(|| rest.to_owned())
}

/// A session's name as people read it: a chief of staff's by its project's
/// name, "Chief of staff (Goblin Trading)", never its id; any other as it
/// is.
fn who(session: Option<&str>, project_name: Option<&str>) -> String {
    let Some(s) = session.map(str::trim).filter(|s| !s.is_empty()) else { return "This agent".to_owned() };
    if legacy_character(s).is_none() {
        return s.to_owned();
    }
    match project_name.map(str::trim).filter(|n| !n.is_empty()) {
        Some(n) => format!("{} ({n})", arugula_control_wire::sessions::CHIEF_OF_STAFF),
        None => arugula_control_wire::sessions::CHIEF_OF_STAFF.to_owned(),
    }
}

/// The error on one line, cut to [`WHY_MAX`], with no closing stop.
fn one_line(why: &str) -> String {
    let one = why.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut cut: String = one.chars().take(WHY_MAX).collect();
    if one.chars().count() > WHY_MAX {
        cut = cut.trim_end().to_owned() + "\u{2026}";
    }
    let cut = cut.trim_end_matches('.');
    if cut.is_empty() { "its turn failed".to_owned() } else { cut.to_owned() }
}

/// The line: who couldn't answer, what went wrong and what to do. Every
/// word of a failed turn's line is here.
fn words(who: &str, machine: &str, cause: &Cause, fix: Fix, why: &str) -> String {
    let what = match cause {
        Cause::SignedOut => {
            let step = match fix {
                Fix::SignIn => format!("Sign in again: press Enter on `{SIGN_IN}` in the terminal below."),
                Fix::Pane => format!("Sign in again: run `{SIGN_IN}` in a terminal on {machine}."),
                Fix::Hosted => "Sign in again with Sign in with Claude on its workspace's page.".to_owned(),
            };
            let shared = match fix {
                Fix::Hosted => String::new(),
                _ => format!(" Every Claude agent on {machine} shares this sign-in."),
            };
            format!("Claude Code on {machine} is signed out. {step}{shared}")
        }
        Cause::NoCredit => {
            format!(
                "the Anthropic account Claude Code uses on {machine} is out of credit. Add credit to it, then ask again."
            )
        }
        Cause::RateLimited { resets: Some(at) } => {
            format!("Claude Code on {machine} hit its usage limit. It resets {at}: ask again then.")
        }
        Cause::RateLimited { resets: None } => {
            format!("Claude Code on {machine} hit its rate limit. Ask again in a few minutes.")
        }
        Cause::Overloaded => "Anthropic's API is overloaded. Ask again in a few minutes.".to_owned(),
        Cause::Unknown => format!("{}. Open its pane.", one_line(why)),
    };
    format!("{who} couldn't answer: {what}")
}

/// The sign-in terminal opened last, and when.
type SignedIn = Option<(PaneId, Instant)>;

/// Posts a line for each failed turn the mux tells, as they come.
pub async fn keep_posting(app: Arc<App>, mut failed: tokio::sync::mpsc::UnboundedReceiver<Failed>) {
    let mut signin: SignedIn = None;
    while let Some(f) = failed.recv().await {
        post(&app, &f, &mut signin).await;
    }
}

async fn post(app: &App, f: &Failed, signin: &mut SignedIn) {
    let Some(e) = app.control.enrolled() else { return };
    let machine = e.keys.id();
    let session = crate::agent_mentions::session_name(app, f.pane).await;
    let conversation = crate::agent_mentions::conversation(app, f.pane).await;
    let cause = cause(&f.why);
    let mut chip = f.pane;
    let fix = match cause {
        Cause::SignedOut if e.saved.is_hosted() => Fix::Hosted,
        Cause::SignedOut => match sign_in_terminal(app, f.pane, signin).await {
            Some(t) => {
                chip = t;
                Fix::SignIn
            }
            None => Fix::Pane,
        },
        _ => Fix::Pane,
    };
    let project = match session.as_deref().and_then(legacy_character) {
        Some((_, p)) => project_name(app, p).await,
        None => None,
    };
    let who = who(session.as_deref(), project.as_deref());
    let text = words(&who, &machine_name(app, &e).await, &cause, fix, &f.why);
    for (room, parent) in rooms(&f.tags) {
        let body = body(&text, &machine, chip, f.pane, session.as_deref(), conversation.as_deref(), parent);
        match app.control.cloud_patient(reqwest::Method::POST, &agent_messages(&room), Some(&body)).await {
            Ok(_) => info!(pane = f.pane, room, ?cause, "said in the room that its turn failed"),
            Err(e) => warn!(pane = f.pane, room, error = %e, "can't say in the room that its turn failed"),
        }
    }
}

/// This machine's name as people know it: control's directory's, else its
/// hostname.
async fn machine_name(app: &App, e: &crate::control::Enrolled) -> String {
    let listed = match app.control.directory().await {
        Ok((_, v)) => v["daemons"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|d| d["id"].as_str() == Some(e.saved.cert.device.as_str()))
            .and_then(|d| d["name"].as_str())
            .map(str::trim)
            .filter(|n| !n.is_empty())
            .map(str::to_owned),
        Err(_) => None,
    };
    listed.or_else(crate::hostname).unwrap_or_else(|| "this machine".to_owned())
}

/// A project's name: from a session in it here, else control's word.
async fn project_name(app: &App, project: &str) -> Option<String> {
    let sessions = app.mux.api(Api::Sessions).await.unwrap_or_default();
    if let Some(p) = sessions.into_iter().filter_map(|s| s.project).find(|p| p.id == project && p.name != p.id) {
        return Some(p.name);
    }
    crate::mcp::issues::project_now(&app.control, project).await.map(|p| p.name).filter(|n| n != project)
}

/// A terminal on this machine with [`SIGN_IN`] typed in, not run, beside
/// the session in `pane`: the last one opened while it's fresh and still
/// open, else a new one. None when none could be opened.
async fn sign_in_terminal(app: &App, pane: PaneId, signin: &mut SignedIn) -> Option<PaneId> {
    if let Some((t, at)) = *signin
        && at.elapsed() < SIGN_IN_FRESH
        && app.mux.api(|r| Api::Pane(t, r)).await.flatten().is_some_and(|p| p.running())
    {
        return Some(t);
    }
    let run = RunRequest { from_pane: Some(pane), ..Default::default() };
    let t = match app.mux.api(|r| Api::Run(run, r)).await {
        Some(Ok(t)) => t,
        Some(Err(e)) => {
            warn!(pane, error = %e, "can't open a terminal to sign in from");
            return None;
        }
        None => return None,
    };
    // Typed once the shell shows its prompt, so the shell draws it as its
    // own; a shell with no integration never says, and gets it anyway.
    let start = Instant::now();
    while start.elapsed() < PROMPT_WAIT {
        match app.mux.api(|r| Api::Pane(t, r)).await.flatten() {
            Some(p) if p.status().at_prompt => break,
            Some(_) => tokio::time::sleep(Duration::from_millis(100)).await,
            None => return None,
        }
    }
    app.mux.send(Cmd::Input { client: None, pane: t, data: SIGN_IN.as_bytes().to_vec() });
    info!(pane, terminal = t, "opened a terminal to sign Claude Code in from");
    *signin = Some((t, Instant::now()));
    Some(t)
}

/// The rooms a failed turn answered, each once, with the thread to answer
/// in: a reply's root, or none for a top-level message. A watch's message
/// is no room's.
fn rooms(tags: &[MentionTag]) -> Vec<(String, Option<i64>)> {
    let mut out: Vec<(String, Option<i64>)> = vec![];
    for t in tags.iter().filter(|t| t.watch.is_none() && !t.room.is_empty()) {
        let parent = t.thread.as_ref().map(|th| th.root).filter(|&root| root != t.seq);
        if !out.iter().any(|(r, p)| *r == t.room && *p == parent) {
            out.push((t.room.clone(), parent));
        }
    }
    out
}

/// The post: as the session's own (its name, conversation and pane
/// `from`), so it isn't told to the session, with a chip that opens
/// `chip`: its pane, or the terminal to sign in from.
fn body(
    text: &str,
    machine: &str,
    chip: PaneId,
    from: PaneId,
    session: Option<&str>,
    conversation: Option<&str>,
    parent: Option<i64>,
) -> Value {
    let mut body = json!({ "text": text, "pane": { "machine": machine, "pane": chip.to_string() }, "from_pane": from });
    if let Some(s) = session {
        body["session"] = json!(s);
    }
    if let Some(c) = conversation {
        body["conversation"] = json!(c);
    }
    if let Some(p) = parent {
        body["parent"] = json!(p);
    }
    body
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent_mentions::MentionThread;

    fn tag(room: &str, seq: i64, root: Option<i64>) -> MentionTag {
        MentionTag {
            room: room.into(),
            seq,
            headline: String::new(),
            thread: root.map(|root| MentionThread {
                root,
                head: String::new(),
                line: String::new(),
                tail: String::new(),
            }),
            watch: None,
        }
    }

    #[test]
    fn a_sign_out_is_known_however_it_is_said() {
        for why in [
            "Authentication required",
            "Failed to authenticate: OAuth session expired and could not be refreshed",
            "API Error: 401 {\"type\":\"error\",\"error\":{\"type\":\"authentication_error\"}}",
            "Invalid API key · Please run /login",
            "OAuth token has expired. Please obtain a new token or refresh your existing token.",
            "authentication failed",
        ] {
            assert_eq!(cause(why), Cause::SignedOut, "{why}");
        }
    }

    #[test]
    fn credit_limits_and_overload_are_known_and_the_rest_is_not() {
        assert_eq!(cause("Internal error: Credit balance is too low"), Cause::NoCredit);
        assert_eq!(cause("billing error"), Cause::NoCredit);
        assert_eq!(
            cause("5-hour limit reached ∙ resets 3pm (Europe/London)"),
            Cause::RateLimited { resets: Some("3pm (Europe/London)".into()) }
        );
        assert_eq!(cause("API Error: 429 rate_limit_error"), Cause::RateLimited { resets: None });
        assert_eq!(cause("rate limit"), Cause::RateLimited { resets: None });
        assert_eq!(cause("API Error: 529 {\"type\":\"overloaded_error\"}"), Cause::Overloaded);
        assert_eq!(cause("Overloaded"), Cause::Overloaded);
        for why in ["its turn failed", "server error", "listening on :4010", "max output tokens", "pid 14011 exited"] {
            assert_eq!(cause(why), Cause::Unknown, "{why}");
        }
    }

    #[test]
    fn a_chief_of_staff_goes_by_its_projects_name_never_its_id() {
        assert_eq!(who(Some("Chief of staff · prj_72aa59"), Some("Goblin Trading")), "Chief of staff (Goblin Trading)");
        assert_eq!(who(Some("Chief of staff · prj_72aa59"), None), "Chief of staff");
        assert_eq!(who(Some("Release lead"), Some("Goblin Trading")), "Release lead");
        assert_eq!(who(Some(" "), None), "This agent");
        assert_eq!(who(None, None), "This agent");
    }

    #[test]
    fn a_sign_out_says_where_and_how_to_sign_in_again() {
        let who = "Chief of staff (Goblin Trading)";
        assert_eq!(
            words(who, "basil", &Cause::SignedOut, Fix::SignIn, "Authentication required"),
            "Chief of staff (Goblin Trading) couldn't answer: Claude Code on basil is signed out. Sign in again: press \
             Enter on `claude auth login` in the terminal below. Every Claude agent on basil shares this sign-in."
        );
        assert_eq!(
            words(who, "basil", &Cause::SignedOut, Fix::Pane, "Authentication required"),
            "Chief of staff (Goblin Trading) couldn't answer: Claude Code on basil is signed out. Sign in again: run \
             `claude auth login` in a terminal on basil. Every Claude agent on basil shares this sign-in."
        );
        let hosted = words(who, "hw-1", &Cause::SignedOut, Fix::Hosted, "401");
        assert!(
            hosted.ends_with("is signed out. Sign in again with Sign in with Claude on its workspace's page."),
            "{hosted}"
        );
    }

    #[test]
    fn credit_limits_and_overload_say_what_to_do() {
        let w = |c: Cause| words("Release lead", "basil", &c, Fix::Pane, "x");
        assert_eq!(
            w(Cause::NoCredit),
            "Release lead couldn't answer: the Anthropic account Claude Code uses on basil is out of credit. Add credit \
             to it, then ask again."
        );
        assert_eq!(
            w(Cause::RateLimited { resets: Some("3pm".into()) }),
            "Release lead couldn't answer: Claude Code on basil hit its usage limit. It resets 3pm: ask again then."
        );
        assert_eq!(
            w(Cause::RateLimited { resets: None }),
            "Release lead couldn't answer: Claude Code on basil hit its rate limit. Ask again in a few minutes."
        );
        assert_eq!(
            w(Cause::Overloaded),
            "Release lead couldn't answer: Anthropic's API is overloaded. Ask again in a few minutes."
        );
    }

    #[test]
    fn an_unknown_error_is_said_as_it_came_on_one_line() {
        let w = |why: &str| words("This agent", "basil", &Cause::Unknown, Fix::Pane, why);
        assert_eq!(
            w("Server error.\n  Try again."),
            "This agent couldn't answer: Server error. Try again. Open its pane."
        );
        assert_eq!(w("  "), "This agent couldn't answer: its turn failed. Open its pane.");
        let long = w(&"x".repeat(500));
        assert!(long.starts_with("This agent couldn't answer: xxx") && long.contains("x\u{2026}. Open"), "{long}");
    }

    #[test]
    fn a_status_code_counts_only_as_a_number_of_its_own() {
        assert!(code("api error: 401 unauthorized", "401"));
        assert!(code("(401)", "401"));
        assert!(!code("pane 14011", "401"));
        assert!(!code("x4010", "401"));
    }

    #[test]
    fn each_room_is_told_once_in_its_thread_and_a_watch_is_no_room() {
        let mut watch = tag("wch_1", 0, None);
        watch.watch = Some("wch_1".into());
        let tags = [
            tag("ch_staff", 4, Some(4)),
            tag("ch_staff", 5, None),
            tag("ch_b", 9, Some(2)),
            tag("ch_b", 10, Some(2)),
            watch,
        ];
        assert_eq!(rooms(&tags), [("ch_staff".to_owned(), None), ("ch_b".to_owned(), Some(2))]);
    }

    #[test]
    fn the_post_is_the_sessions_own_and_its_chip_opens_the_fix() {
        let b = body("x", "m1", 7, 7, Some("Chief of staff"), Some("conv"), Some(3));
        assert_eq!(
            b,
            json!({ "text": "x", "pane": { "machine": "m1", "pane": "7" }, "from_pane": 7,
                "session": "Chief of staff", "conversation": "conv", "parent": 3 })
        );
        assert_eq!(
            body("x", "m1", 9, 7, None, None, None),
            json!({ "text": "x", "pane": { "machine": "m1", "pane": "9" }, "from_pane": 7 }),
            "a sign-in terminal's chip, still the session's post"
        );
    }
}
