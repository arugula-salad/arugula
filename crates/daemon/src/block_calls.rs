//! Who may call a block's method (#1796). Each kind's `KINDS` row lists its
//! methods and who may call each (`arugula_proto::block_kind`); `api::call`
//! looks the method up with [`method`] and checks it with [`may`]. A
//! guest's role on the session (viewer or editor) is `authz`'s, by the
//! method's name, before that: the two agree (the tests here).
//!
//! An unlisted method isn't refused yet. It's allowed as [`today`] says,
//! the rules `call` kept before methods were declared, and when its block
//! answers it, [`unlisted`] logs it as a call that refusing would refuse.
//! After a week of those, [`method`] refuses it instead.

use arugula_proto::{
    BlockType, PaneId,
    block_kind::{CARDS, May},
};
use axum::http::{Method, StatusCode};
use tracing::warn;

use crate::{
    acl::Principal,
    api::{ApiError, Res},
    server::App,
};

/// A method's row, as `call` checks it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Called {
    pub may: May,
    pub records_by: bool,
    /// Its kind lists it. An unlisted one goes by [`today`], and is logged.
    pub listed: bool,
}

/// `name`'s row in `kind`'s methods; a pane that isn't a block is a
/// terminal.
pub(crate) fn method(kind: BlockType, name: &str) -> Res<Called> {
    let Some(m) = kind.spec().method(name) else {
        // #1796's last step: `return Err(refuse_unlisted(kind, name));` here, and `today` goes.
        let (may, records_by) = today(kind, name);
        return Ok(Called { may, records_by, listed: false });
    };
    Ok(Called { may: m.may, records_by: m.records_by, listed: true })
}

/// Who's calling, as far as a method's `may` asks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Caller {
    /// The owner (`Principal::Owner`): a team's other owner is too.
    pub owner: bool,
    /// From a device of another account than this machine's.
    pub foreign: bool,
    /// An agent on the owner's CLI, which says so (`invite::agent`).
    pub agent: bool,
}

impl Caller {
    /// Its word in a log line and a telemetry key: never who it is.
    pub fn word(self) -> &'static str {
        match self {
            Caller { owner: false, .. } => "guest",
            Caller { foreign: true, .. } => "team-owner",
            Caller { agent: true, .. } => "agent",
            _ => "owner",
        }
    }
}

/// Why a method is refused someone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Why {
    /// Not the owner, or a team's other owner where this machine's own
    /// account is asked for.
    NotOwner,
    /// An agent on the owner's CLI.
    Agent,
}

/// Whether `may` refuses `c`, before driving: `Drive` is the mux's to say
/// for a guest ([`may`]).
pub(crate) fn refused(may: May, c: Caller) -> Option<Why> {
    let account = c.owner && !c.foreign;
    match may {
        May::Read | May::Write | May::Drive => None,
        May::Owner | May::OwnerNotAgent | May::Account | May::AccountNotAgent if !c.owner => Some(Why::NotOwner),
        May::Account | May::AccountNotAgent if !account => Some(Why::NotOwner),
        May::OwnerNotAgent | May::AccountNotAgent if c.agent => Some(Why::Agent),
        May::Owner | May::OwnerNotAgent | May::Account | May::AccountNotAgent => None,
    }
}

/// Refused unless `c` may call `name` of block (or pane) `id` as `may`
/// says. A guest who drives needs the owner's trust (#959).
pub(crate) async fn may(
    app: &App,
    who: &Principal,
    c: Caller,
    id: PaneId,
    kind: BlockType,
    name: &str,
    may: May,
) -> Res<()> {
    if let Some(why) = refused(may, c) {
        return Err(ApiError(StatusCode::FORBIDDEN, refusal(kind, name, why).into()));
    }
    if may == May::Drive && !c.owner {
        crate::api::may_drive(app, who, id).await?;
    }
    Ok(())
}

/// What a refusal says: each kind's words, as `call` said them.
fn refusal(kind: BlockType, name: &str, why: Why) -> &'static str {
    let share = crate::doc_shares::METHODS.contains(&name);
    match kind {
        BlockType::Invite => crate::invite::OWNER_ONLY,
        BlockType::Doc if CARDS.contains(&name) => crate::mux::DOC_OWNER_ONLY,
        BlockType::Doc if share && why == Why::Agent => crate::doc_shares::AGENT_ASKS,
        BlockType::Doc if share => crate::doc_shares::OWNER_ONLY,
        BlockType::Agents => crate::api::OWN_ACCOUNT_ONLY,
        _ if why == Why::Agent => "only the owner can do that, not an agent on their CLI",
        _ => "only the owner can do that",
    }
}

/// Who might call a method `kind` doesn't list, and whether it's recorded
/// as theirs: the rules `call` had before methods were declared, by the
/// method's name, with the three holes #1796 found closed (an agent's
/// `start`, `resume` and `fork` drive it; a Doc's `doc_rename` is the
/// owner's; an invite is this machine's own account's). Each declared
/// method is the same (tested). It goes when unlisted methods are refused.
pub(crate) fn today(kind: BlockType, name: &str) -> (May, bool) {
    use BlockType as T;
    let card = CARDS.contains(&name);
    let path = format!(
        "/api/blocks/7/call/{}",
        percent_encoding::utf8_percent_encode(name, percent_encoding::NON_ALPHANUMERIC)
    );
    let post = Method::POST;
    let may = match kind {
        T::Invite => May::AccountNotAgent,
        T::Agent | T::Chat if matches!(name, "start" | "resume" | "fork") => May::Drive,
        T::Doc if card || crate::doc_shares::METHODS.contains(&name) => May::AccountNotAgent,
        T::Agents if card || matches!(name, "revoke" | "run_there") => May::Account,
        T::Forge if name == "native_issue" => May::Account,
        // The block refuses anyone it would name.
        T::File if name == "open" => May::Owner,
        _ => match crate::authz::policy(&post, &path) {
            crate::authz::Policy::Owner => May::Owner,
            _ if crate::ops::drives(&post, &path) => May::Drive,
            _ if (card || name == "continue") && !matches!(kind, T::Workspace | T::App | T::Forge | T::Browser) => {
                May::Drive
            }
            crate::authz::Policy::On(_, arugula_core::Role::Viewer) => May::Read,
            _ => May::Write,
        },
    };
    let records_by = matches!(
        name,
        "approve"
            | "expire"
            | "deny"
            | "answer"
            | "decline"
            | "send"
            | "terminal"
            | "open"
            | "comment"
            | "review"
            | "line_comment"
            | "unpend"
            | "merge"
            | "rerun_checks"
            | "revise"
            | "drop"
    );
    (may, records_by)
}

/// An unlisted method's call, answered by its block as `out`: the
/// telemetry key of a call refusing would refuse, or None when the block
/// has no such method (refused already).
pub(crate) fn would_refuse(
    kind: BlockType,
    name: &str,
    c: Caller,
    out: &Result<serde_json::Value, String>,
) -> Option<String> {
    if out.as_ref().is_err_and(|e| e.starts_with(&crate::block::no_method(kind, name))) {
        return None;
    }
    let kind = serde_json::to_value(kind).ok()?.as_str()?.to_owned();
    Some(format!("{kind}.{name}.{}", c.word()))
}

/// Logs an unlisted method's call that its block answered: a `warn!`
/// naming the kind, the method and who (never its arguments), and a count
/// in telemetry's day.
pub(crate) fn unlisted(kind: BlockType, name: &str, c: Caller, out: &Result<serde_json::Value, String>) {
    let Some(key) = would_refuse(kind, name, c, out) else { return };
    warn!(
        kind = ?kind,
        method = ?name,
        who = c.word(),
        "a block method its kind doesn't list was called: unlisted methods will be refused (#1796)"
    );
    crate::telemetry::would_refuse(&key);
}

#[cfg(test)]
mod tests {
    use arugula_core::Role;
    use arugula_proto::block_kind::KINDS;
    use serde_json::json;

    use super::*;
    use crate::authz::{Policy, policy};

    const OWNER: Caller = Caller { owner: true, foreign: false, agent: false };
    const AGENT: Caller = Caller { owner: true, foreign: false, agent: true };
    const TEAM: Caller = Caller { owner: true, foreign: true, agent: false };
    const GUEST: Caller = Caller { owner: false, foreign: false, agent: false };

    /// `method`'s answer, which refuses nothing yet.
    fn row(kind: BlockType, name: &str) -> Called {
        method(kind, name).unwrap_or_else(|e| panic!("{kind:?}'s {name} refused: {}", e.1))
    }

    fn route(name: &str) -> Policy {
        policy(&Method::POST, &format!("/api/blocks/7/call/{name}"))
    }

    /// Who may call `name` of `kind`, and whether it's recorded as theirs:
    /// one letter each for the owner, an agent on their CLI, a team's other
    /// owner, a guest with write (`d`: if the owner trusts them to drive)
    /// and a guest who only watches; then ` by` if it's recorded.
    fn outcome(kind: BlockType, name: &str) -> String {
        let called = row(kind, name);
        let mut s = String::new();
        for c in [OWNER, AGENT, TEAM] {
            s.push(if refused(called.may, c).is_none() { 'y' } else { 'n' });
        }
        for role in [Role::Editor, Role::Viewer] {
            let passes = match route(name) {
                Policy::On(_, need) => role >= need,
                _ => false,
            };
            s.push(match (passes && refused(called.may, GUEST).is_none(), called.may) {
                (false, _) => 'n',
                (true, May::Drive) => 'd',
                (true, _) => 'y',
            });
        }
        if called.records_by {
            s.push_str(" by");
        }
        s
    }

    /// Every declared method, and a card on each kind: who may call it,
    /// written out. It's what `call` and `authz` allowed before methods were
    /// declared; a change here is a change in who may.
    #[test]
    fn who_may_call_each_method() {
        use BlockType::*;
        const W: &str = "yyyyn";
        const D: &str = "yyydn";
        const O: &str = "yyynn";
        let agent: &[(&str, &str)] = &[
            ("send", "yyydn by"),
            ("cancel", W),
            ("continue", D),
            ("start", D),
            ("resume", D),
            ("fork", D),
            ("forget", W),
            ("set_title", W),
            ("set_work", W),
            ("set_model", W),
            ("state", W),
            ("spend", W),
            ("turn_result", W),
            ("image", "yyyyy"),
            ("answer", "yyydn by"),
            ("approve", "yyydn by"),
        ];
        let want: &[(BlockType, &[(&str, &str)])] = &[
            (Terminal, &[("send", "yyydn by"), ("keys", D), ("capture", W), ("answer", "yyydn by")]),
            (Browser, &[("navigate", W), ("reload", W), ("back", W), ("state", W), ("answer", "yyyyn by")]),
            (Agent, agent),
            (
                Editor,
                &[("report", W), ("continue", D), ("start", W), ("state", W), ("theme", W), ("answer", "yyydn by")],
            ),
            (Diff, &[("refresh", W), ("file", W), ("base", W), ("state", W), ("answer", "yyydn by")]),
            (File, &[("goto", W), ("open", "yyynn by"), ("refresh", W), ("state", W), ("answer", "yyydn by")]),
            (Remote, &[("answer", "yyydn by")]),
            (
                Workspace,
                &[
                    ("refresh", W),
                    ("expire", "yyyyn by"),
                    ("env", W),
                    ("principals", O),
                    ("member", W),
                    ("why", W),
                    ("hud", O),
                    ("graph", O),
                    ("state", W),
                    ("approve", "yyyyn by"),
                    ("answer", "yyyyn by"),
                ],
            ),
            (App, &[("send", "yyydn by"), ("enter", O), ("reload", W), ("state", W), ("approve", "yyyyn by")]),
            (
                Forge,
                &[
                    ("refresh", W),
                    ("login", O),
                    ("comment", "yyyyn by"),
                    ("review", "yyyyn by"),
                    ("line_comment", "yyyyn by"),
                    ("unpend", "yyyyn by"),
                    ("pending", W),
                    ("files", W),
                    ("merge", "yyyyn by"),
                    ("rerun_checks", "yyyyn by"),
                    ("live", O),
                    ("hold", W),
                    ("release", W),
                    ("agent", O),
                    ("revise", "yyyyn by"),
                    ("redraft", W),
                    ("drop", "yyyyn by"),
                    ("diff", O),
                    ("checkout", O),
                    ("drafts", W),
                    ("state", W),
                    ("native_issue", "yynnn"),
                    ("answer", "yyyyn by"),
                ],
            ),
            (Invite, &[("draft", "ynnnn"), ("drafts", "ynnnn"), ("state", "ynnnn"), ("answer", "ynnnn by")]),
            (
                Agents,
                &[
                    ("refresh", W),
                    ("recipes", O),
                    ("offer", O),
                    ("unoffer", O),
                    ("run_here", O),
                    ("run_there", "yynnn"),
                    ("revoke", "yynnn"),
                    ("answer", "yynnn by"),
                ],
            ),
            (
                Doc,
                &[
                    ("doc_share_ask", O),
                    ("doc_outline", O),
                    ("doc_fill", O),
                    ("doc_add_section", O),
                    ("doc_rename", O),
                    ("doc_asset_put", O),
                    ("doc_asset", "yyyyy"),
                    ("doc_share", "ynnnn"),
                    ("doc_share_update", "ynnnn"),
                    ("doc_shares", "ynnnn"),
                    ("doc_unshare", "ynnnn"),
                    ("state", W),
                    ("answer", "ynnnn by"),
                ],
            ),
            (Chat, agent),
            (TeamChat, &[("route", W), ("state", W), ("answer", "yyydn by")]),
            (Board, &[("state", W), ("answer", "yyydn by")]),
            (Embed, &[("state", W), ("answer", "yyydn by")]),
        ];
        assert_eq!(want.len(), KINDS.len(), "a kind with no row here");
        for (kind, methods) in want {
            let spec = kind.spec();
            for (name, w) in *methods {
                assert!(spec.method(name).is_some(), "{kind:?} doesn't list {name}");
                assert_eq!(outcome(*kind, name), *w, "who may call {kind:?}'s {name}");
            }
            for m in spec.methods {
                assert!(methods.iter().any(|(n, _)| *n == m.name), "{kind:?}'s {} isn't written out here", m.name);
            }
        }
    }

    /// Each declared method, and each kind's cards, are what `call` allowed
    /// before they were declared: so day one is as before.
    #[test]
    fn each_declared_method_is_as_today() {
        for k in KINDS {
            let names = k.methods.iter().map(|m| m.name).chain(CARDS);
            for name in names {
                let m = k.method(name).unwrap();
                assert_eq!((m.may, m.records_by), today(k.kind, name), "{:?}'s {name}", k.kind);
            }
        }
    }

    /// `authz` checks a guest's role by the method's name, before `call`:
    /// a method a viewer may call is one `authz` lets a viewer reach, one a
    /// guest with write may call is an editor's there, and an owner's is
    /// never a guest's. So the table is never looser than `authz` decides.
    #[test]
    fn authz_agrees_with_the_table() {
        for k in KINDS {
            for m in k.methods {
                let route = route(m.name);
                let ok = match m.may {
                    May::Read => route == Policy::On(7, Role::Viewer),
                    May::Write | May::Drive => route == Policy::On(7, Role::Editor),
                    _ => matches!(route, Policy::Owner | Policy::On(7, Role::Editor)),
                };
                assert!(ok, "{:?}'s {} is {:?}, but authz says {route:?}", k.kind, m.name, m.may);
            }
        }
    }

    /// An unlisted method goes by today's rules, and is marked unlisted.
    #[test]
    fn an_unlisted_method_goes_as_today() {
        let c = row(BlockType::Forge, "suggest");
        assert_eq!(c, Called { may: May::Write, records_by: false, listed: false });
        let c = row(BlockType::Invite, "anything");
        assert_eq!((c.may, c.listed), (May::AccountNotAgent, false));
        let c = row(BlockType::Terminal, "mouse");
        assert_eq!((c.may, c.listed), (May::Drive, false));
        // A name the router decoded is checked as the router saw it.
        assert_eq!(row(BlockType::Board, "a/b").may, May::Write);
        assert!(row(BlockType::Forge, "merge").listed);
    }

    #[test]
    fn refusals_say_what_they_said() {
        assert_eq!(refused(May::Owner, AGENT), None);
        assert_eq!(refused(May::Owner, TEAM), None);
        assert_eq!(refused(May::Account, TEAM), Some(Why::NotOwner));
        assert_eq!(refused(May::AccountNotAgent, AGENT), Some(Why::Agent));
        assert_eq!(refused(May::Drive, GUEST), None, "the mux decides who drives");
        assert_eq!(refusal(BlockType::Doc, "doc_share", Why::Agent), crate::doc_shares::AGENT_ASKS);
        assert_eq!(refusal(BlockType::Doc, "doc_share", Why::NotOwner), crate::doc_shares::OWNER_ONLY);
        assert_eq!(refusal(BlockType::Doc, "approve", Why::Agent), crate::mux::DOC_OWNER_ONLY);
        assert_eq!(refusal(BlockType::Invite, "draft", Why::Agent), crate::invite::OWNER_ONLY);
        assert_eq!(refusal(BlockType::Agents, "revoke", Why::NotOwner), crate::api::OWN_ACCOUNT_ONLY);
        assert_eq!(refusal(BlockType::Forge, "native_issue", Why::NotOwner), "only the owner can do that");
    }

    /// A captured log, for the test below.
    #[derive(Clone, Default)]
    struct Log(std::sync::Arc<std::sync::Mutex<Vec<u8>>>);

    impl std::io::Write for Log {
        fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(b);
            Ok(b.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    /// An unlisted method its block answers is logged as a would-be
    /// refusal, by kind, method and who, never its arguments; one the
    /// block has no such method for isn't.
    #[test]
    fn an_unlisted_method_answered_is_logged_as_a_would_be_refusal() {
        let answered = Ok(json!({ "ok": true }));
        assert_eq!(would_refuse(BlockType::Forge, "suggest", GUEST, &answered).as_deref(), Some("forge.suggest.guest"));
        let failed = Err("a bad line".to_owned());
        assert_eq!(would_refuse(BlockType::TeamChat, "pin", AGENT, &failed).as_deref(), Some("team_chat.pin.agent"));
        let none = Err(crate::block::no_method(BlockType::Forge, "nope"));
        assert_eq!(would_refuse(BlockType::Forge, "nope", OWNER, &none), None);

        let log = Log::default();
        let w = log.clone();
        let sub = tracing_subscriber::fmt().with_writer(move || w.clone()).with_ansi(false).finish();
        tracing::subscriber::with_default(sub, || {
            unlisted(BlockType::Forge, "suggest", TEAM, &answered);
            unlisted(BlockType::Forge, "nope", OWNER, &none);
            // A guest's: the case the week of logs is for.
            unlisted(BlockType::Board, "pin", GUEST, &answered);
        });
        let text = String::from_utf8(log.0.lock().unwrap().clone()).unwrap();
        assert_eq!(text.lines().count(), 2, "{text}");
        let guest = text.lines().nth(1).unwrap();
        assert!(
            guest.contains("kind=Board") && guest.contains("method=\"pin\"") && guest.contains("who=\"guest\""),
            "{guest}"
        );
        assert!(text.contains("WARN"), "{text}");
        assert!(
            text.contains("kind=Forge") && text.contains("method=\"suggest\"") && text.contains("who=\"team-owner\""),
            "{text}"
        );

        let mut counts = arugula_control_wire::telemetry::Counts::default();
        crate::telemetry::add_would_refuse(&mut counts, "forge.line_comment.guest");
        crate::telemetry::add_would_refuse(&mut counts, "forge.line_comment.guest");
        crate::telemetry::add_would_refuse(&mut counts, "forge.what ever.guest");
        assert_eq!(counts.would_refuse.into_iter().collect::<Vec<_>>(), [("forge.line_comment.guest".to_owned(), 2)]);
    }
}
