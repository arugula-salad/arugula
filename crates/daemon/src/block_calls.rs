//! Who may call a block's method (#1796). Each kind's `KINDS` row lists its
//! methods and who may call each (`arugula_proto::block_kind`); `api::call`
//! looks the method up with [`method`] and checks it with [`may`]. A
//! guest's role on the session (viewer or editor) is `authz`'s, by the
//! method's name, before that: the two agree (the tests here).
//!
//! A method its kind doesn't list is refused, as one its block doesn't
//! have: a week of logging them (daemon v0.70.205) found none a person
//! called.

use arugula_proto::{
    BlockType, PaneId,
    block_kind::{CARDS, May},
};
use axum::http::StatusCode;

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
}

/// `name`'s row in `kind`'s methods; a pane that isn't a block is a
/// terminal. One its kind doesn't list is refused before anyone's checked,
/// in the words of a block that has no such method.
pub(crate) fn method(kind: BlockType, name: &str) -> Res<Called> {
    let Some(m) = kind.spec().method(name) else {
        return Err(ApiError(StatusCode::BAD_REQUEST, crate::block::no_method(kind, name)));
    };
    Ok(Called { may: m.may, records_by: m.records_by })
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

#[cfg(test)]
mod tests {
    use arugula_core::Role;
    use arugula_proto::block_kind::KINDS;

    use axum::http::Method;

    use super::*;
    use crate::authz::{Policy, policy};

    const OWNER: Caller = Caller { owner: true, foreign: false, agent: false };
    const AGENT: Caller = Caller { owner: true, foreign: false, agent: true };
    const TEAM: Caller = Caller { owner: true, foreign: true, agent: false };
    const GUEST: Caller = Caller { owner: false, foreign: false, agent: false };

    /// `method`'s answer for a method `kind` lists.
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
            ("interrupt", "yyyyn by"),
            ("continue", D),
            ("start", D),
            ("resume", D),
            ("fork", D),
            // Arugula #2289: its process stopped and started again, as `start` starts it.
            ("restart", "yyydn by"),
            // Arugula #2392: the sign-in is kept in the owner's Claude Code.
            ("mcp_sign_in", "yyynn by"),
            // Arugula #2414: the person's setting, not an agent's or a guest's.
            ("mcp_hide", "ynynn"),
            ("mcp_show", "ynynn"),
            ("forget", W),
            ("set_title", W),
            ("set_work", W),
            ("set_model", W),
            ("set_call_character", "ynnnn"),
            ("set_recipe_mark", "ynnnn"),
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
                    ("threads", W),
                    ("reply", "yyyyn by"),
                    ("viewed", W),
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

    /// Every method a kind lists, and its cards, still reach the checks.
    #[test]
    fn each_declared_method_is_called() {
        for k in KINDS {
            for name in k.methods.iter().map(|m| m.name).chain(CARDS) {
                let m = k.method(name).unwrap();
                assert_eq!(row(k.kind, name), Called { may: m.may, records_by: m.records_by }, "{:?}'s {name}", k.kind);
            }
        }
    }

    /// A method its kind doesn't list is refused, whoever calls it, as
    /// one its block doesn't have; a card verb is every kind's.
    #[test]
    fn an_unlisted_method_is_refused() {
        for (kind, name) in [
            (BlockType::Forge, "suggest"),
            (BlockType::Invite, "anything"),
            (BlockType::Terminal, "mouse"),
            (BlockType::Board, "pin"),
            // A name the router decoded is refused as the router saw it.
            (BlockType::Board, "a/b"),
            // Another kind's method.
            (BlockType::Diff, "merge"),
            (BlockType::Agent, "doc_rename"),
        ] {
            let e = method(kind, name).expect_err(name);
            assert_eq!(e.0, StatusCode::BAD_REQUEST, "{kind:?}'s {name}");
            assert_eq!(e.1, crate::block::no_method(kind, name));
        }
        for k in KINDS {
            for name in CARDS {
                assert!(method(k.kind, name).is_ok(), "{:?}'s {name}", k.kind);
            }
        }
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
}
