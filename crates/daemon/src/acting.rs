//! A character's calls to control carry its own credential (Arugula
//! #1910, aru-145), so the platform checks the character's grants on them,
//! never more than its owner's role, and not the machine's.
//!
//! - **Minted per (character, zone, session)** when its session first
//!   calls control, by this machine, signed as itself
//!   (`CHARACTER_CREDENTIALS`): control gives one only to the machine
//!   leading the character's room in the zone under the session's name.
//!   It's short-lived, and minted again at half its life. One is live per
//!   (character, zone, session): a new one, here or on another machine,
//!   revokes the one before, and the character's other sessions in the
//!   zone (Arugula #1914) keep theirs.
//! - **Carried by the daemon alone.** It's kept in memory here, never on
//!   disk, in a block's config, the agent's environment, its prompt or a
//!   tool's answer, nor in a log. An agent block's MCP call runs inside
//!   [`as_character`] when the block is a character's (by its block's own
//!   MCP token, never a header), and only those calls to control carry it
//!   ([`crate::control::Control::cloud`]'s, as `CHARACTER_HEADER`). What
//!   the daemon does for itself, and what a tool leaves running in a task
//!   of its own, is the machine's.
//! - **Fail closed.** A character's call that can't get its credential is
//!   refused, never sent as the machine. Only a control from before
//!   credentials (the route's 404) is sent as the machine, as before; a
//!   call's talker's ([`Acting::call`]) never is.
//! - **Revoked** when its block closes ([`closed`]), and refused by control
//!   once expired, revoked, or presented by another machine; a refusal
//!   forgets it here, so the next call mints again.
//!
//! A character from before rows (a legacy `Chief of staff · prj_…` started
//! before this daemon knew its row) has no (character, zone) here: its
//! calls are the machine's, as they were, until it's started again.

use std::{
    collections::HashMap,
    future::Future,
    sync::{Arc, Mutex, OnceLock, PoisonError},
    time::{Duration, Instant},
};

use arugula_control_wire::sessions::CharacterCredential;

use crate::control::Control;

tokio::task_local! {
    static ACTING: Option<Acting>;
    static TALKER: Option<String>;
}

/// The character a call to control is made for.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Acting {
    /// `chr_…`.
    pub character: String,
    /// The zone its session serves: `team:…` or `account:…`.
    pub zone: String,
    /// Its session's name: this machine leads its room by it. A call's
    /// talker's is a name of its own that leads no room (`Chief of staff ·
    /// call`).
    pub session: String,
    /// A call's talker's (Arugula #2003, #2004): the room whose call it
    /// joins. Its credential only reads, and posts in that room; it's
    /// never sent as the machine, even to a control from before
    /// credentials. None: a session's own.
    pub call: Option<String>,
}

/// Run `f` with its calls to control made for `who`, when it's a
/// character's; else as the machine.
pub async fn as_character<F: Future>(who: Option<Acting>, f: F) -> F::Output {
    match who {
        Some(a) => ACTING.scope(Some(a), f).await,
        None => f.await,
    }
}

/// Run `f` as the machine, inside a character's call too: a credential's
/// own mint and revoke.
pub async fn as_machine<F: Future>(f: F) -> F::Output {
    ACTING.scope(None, f).await
}

/// The character the running call is for, if any.
pub fn current() -> Option<Acting> {
    ACTING.try_with(Clone::clone).ok().flatten()
}

/// Run `f` for a session whose calls are the machine's, but whose call
/// talker is `character`'s (a legacy chief of staff's, Arugula #2236):
/// [`talker`] says so, and nothing else changes.
pub async fn with_talker<F: Future>(character: Option<String>, f: F) -> F::Output {
    match character {
        Some(c) => TALKER.scope(Some(c), f).await,
        None => f.await,
    }
}

/// The character whose call talker's posts are the running call's
/// session's own: the character it's made for, else the one
/// [`with_talker`] named.
pub fn talker() -> Option<String> {
    current().map(|a| a.character).or_else(|| TALKER.try_with(Clone::clone).ok().flatten())
}

/// How long a control that answered 404 for the mint is taken to be from
/// before credentials, before it's asked again.
const OLD_CONTROL: Duration = Duration::from_secs(600);

/// A credential held for one (character, zone, session).
struct Held {
    token: String,
    /// When control said it stops, in ms.
    expires_at: u64,
    /// When it should be minted again: half its life, in ms.
    renew_at: u64,
}

/// This machine's characters' credentials, by (character, zone, session).
/// Memory only.
#[derive(Default)]
pub struct Credentials {
    held: Mutex<HashMap<Acting, Held>>,
    /// Control answered the mint 404 until then: it's from before
    /// credentials.
    old_control: Mutex<Option<Instant>>,
    /// One mint at a time, so two calls at once don't mint twice (the
    /// second would revoke the first's).
    pub(crate) minting: tokio::sync::Mutex<()>,
}

impl Credentials {
    /// The token for `a`, if one is held and isn't due to be minted again
    /// at `now`.
    pub fn fresh(&self, a: &Acting, now: u64) -> Option<String> {
        let held = self.held.lock().unwrap_or_else(PoisonError::into_inner);
        let h = held.get(a)?;
        (now < h.renew_at && now < h.expires_at).then(|| h.token.clone())
    }

    /// Keep what control minted for `a` at `now`.
    pub fn keep(&self, a: &Acting, c: CharacterCredential, now: u64) {
        let renew_at = now + c.expires_at.saturating_sub(now) / 2;
        let h = Held { token: c.token, expires_at: c.expires_at, renew_at };
        self.held.lock().unwrap_or_else(PoisonError::into_inner).insert(a.clone(), h);
    }

    /// Forget `a`'s credential: control refused it.
    pub fn forget(&self, a: &Acting) {
        self.held.lock().unwrap_or_else(PoisonError::into_inner).remove(a);
    }

    /// Forget the credentials `session` held, answering whose each was.
    pub fn forget_session(&self, session: &str) -> Vec<Acting> {
        let mut held = self.held.lock().unwrap_or_else(PoisonError::into_inner);
        let gone: Vec<Acting> =
            held.keys().filter(|a| a.session.eq_ignore_ascii_case(session.trim())).cloned().collect();
        for k in &gone {
            held.remove(k);
        }
        gone
    }

    /// Whether control said it's from before credentials, lately.
    pub fn old_control(&self) -> bool {
        self.old_control.lock().unwrap_or_else(PoisonError::into_inner).is_some_and(|at| at > Instant::now())
    }

    /// Control answered the mint 404.
    pub fn found_old_control(&self) {
        *self.old_control.lock().unwrap_or_else(PoisonError::into_inner) = Some(Instant::now() + OLD_CONTROL);
    }
}

static CONTROL: OnceLock<Arc<Control>> = OnceLock::new();

/// Revoke characters' credentials as their blocks close.
pub fn start(control: Arc<Control>) {
    let _ = CONTROL.set(control);
}

/// An agent block going by `session` closed: its characters' credentials
/// are forgotten here and revoked at control, in the background.
pub fn closed(rt: &tokio::runtime::Handle, session: Option<&str>) {
    let (Some(control), Some(session)) = (CONTROL.get().cloned(), session) else { return };
    let gone = control.credentials().forget_session(session);
    if gone.is_empty() {
        return;
    }
    crate::task::spawn_on(rt, async move {
        for a in gone {
            control.revoke_character(&a).await;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn a(session: &str) -> Acting {
        Acting { character: "chr_1".into(), zone: "team:t".into(), session: session.into(), call: None }
    }

    fn cred(token: &str, expires_at: u64) -> CharacterCredential {
        CharacterCredential { token: token.into(), expires_at }
    }

    #[test]
    fn a_credential_is_minted_again_at_half_its_life() {
        let c = Credentials::default();
        assert_eq!(c.fresh(&a("S"), 0), None);
        c.keep(&a("S"), cred("chc_x", 3_600_000), 0);
        assert_eq!(c.fresh(&a("S"), 1_000).as_deref(), Some("chc_x"));
        assert_eq!(c.fresh(&a("S"), 1_799_999).as_deref(), Some("chc_x"));
        assert_eq!(c.fresh(&a("S"), 1_800_000), None, "due again at half its life");
        // Another session's name never takes it.
        assert_eq!(c.fresh(&a("T"), 1_000), None);
        c.forget(&a("S"));
        assert_eq!(c.fresh(&a("S"), 1_000), None);
    }

    #[test]
    fn a_closed_session_forgets_its_credentials() {
        let c = Credentials::default();
        c.keep(&a("Chief of staff · chr_1"), cred("chc_x", 10), 0);
        let other = Acting {
            character: "chr_2".into(),
            zone: "account:a".into(),
            session: "Scribe · chr_2".into(),
            call: None,
        };
        c.keep(&other, cred("chc_y", 10), 0);
        assert_eq!(c.forget_session(" chief of staff · chr_1 "), vec![a("Chief of staff · chr_1")]);
        assert_eq!(c.fresh(&a("Chief of staff · chr_1"), 1), None);
        assert_eq!(c.fresh(&other, 1).as_deref(), Some("chc_y"));
        assert!(c.forget_session("nobody").is_empty());
    }

    #[test]
    fn two_sessions_of_one_character_in_a_zone_each_keep_their_own() {
        let c = Credentials::default();
        c.keep(&a("Chief of staff · prj_a"), cred("chc_a", 3_600_000), 0);
        c.keep(&a("Chief of staff · prj_b"), cred("chc_b", 3_600_000), 0);
        assert_eq!(c.fresh(&a("Chief of staff · prj_a"), 1).as_deref(), Some("chc_a"));
        assert_eq!(c.fresh(&a("Chief of staff · prj_b"), 1).as_deref(), Some("chc_b"));
        assert_eq!(c.forget_session("Chief of staff · prj_b"), vec![a("Chief of staff · prj_b")]);
        assert_eq!(c.fresh(&a("Chief of staff · prj_a"), 1).as_deref(), Some("chc_a"), "the other session's stays");
    }

    #[test]
    fn the_token_is_never_in_its_debug() {
        let s = format!("{:?}", cred("chc_secret", 1));
        assert!(!s.contains("secret"), "{s}");
    }

    #[tokio::test]
    async fn only_calls_inside_as_character_are_a_characters() {
        assert_eq!(current(), None);
        let got = as_character(Some(a("S")), async { current() }).await;
        assert_eq!(got, Some(a("S")));
        assert_eq!(as_character(None, async { current() }).await, None);
        let inner = as_character(Some(a("S")), as_machine(async { current() })).await;
        assert_eq!(inner, None, "a mint inside a character's call is the machine's");
        // A task of its own is the machine's.
        let spawned = as_character(Some(a("S")), async { tokio::spawn(async { current() }).await.unwrap() }).await;
        assert_eq!(spawned, None);
    }
}
