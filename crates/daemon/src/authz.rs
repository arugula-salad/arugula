//! The API for someone who isn't the owner (M12). The owner can call
//! anything. Anyone else reaches only calls about one pane or block, in a
//! session shared with them: reading it as a viewer, driving it (typing,
//! keys, answering, approving an agent) as an editor. Everything that
//! reaches the machine itself (files, new panes, machines, search across
//! panes, hosts, sharing) stays the owner's. History and events (M112) are
//! read across the panes someone may read, and no others.
//!
//! The WebSocket is checked in the mux, per message; this is the HTTP half.

use std::sync::Arc;

use arugula_core::Role;
use arugula_proto::PaneId;
use axum::{
    Json,
    extract::{Request, State},
    http::{Method, StatusCode},
    middleware::Next,
    response::{IntoResponse, Response},
};
use serde_json::json;

use crate::{acl::Principal, mux::Api, server::App};

/// What a call needs from someone who isn't the owner.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Policy {
    Anyone,
    /// This role on the pane's (or block's) session.
    On(PaneId, Role),
    /// The handler checks (it knows where the new thing goes).
    Handler,
    Owner,
}

/// The path's segments, decoded as the router decodes the ones it hands a
/// handler (`{id}`, `{method}`): a policy is decided on what the handler
/// sees, so `call/%70rincipals` is `call/principals`. None when a segment
/// isn't UTF-8 once decoded (the router refuses those).
pub(crate) fn segments(path: &str) -> Option<Vec<String>> {
    path.trim_start_matches('/')
        .split('/')
        .map(|s| percent_encoding::percent_decode_str(s).decode_utf8().ok().map(|s| s.into_owned()))
        .collect()
}

pub(crate) fn policy(method: &Method, path: &str) -> Policy {
    // An operation (#451) says what it needs in its declaration; it matches
    // the segments decoded, as below.
    if let Some(p) = crate::ops::policy(method, path) {
        return p;
    }
    let Some(parts) = segments(path) else {
        return Policy::Owner;
    };
    let parts: Vec<&str> = parts.iter().map(String::as_str).collect();
    let pane = |s: &str| s.parse::<PaneId>().ok();
    let get = method == Method::GET;
    match parts.as_slice() {
        ["api", "panes", id, "capture" | "tail" | "wait" | "export.cast"] if get => {
            pane(id).map_or(Policy::Owner, |p| Policy::On(p, Role::Viewer))
        }
        ["api", "blocks", id] if get => pane(id).map_or(Policy::Owner, |p| Policy::On(p, Role::Viewer)),
        // M28: the handlers check each editor, and the pane mentioned to.
        ["api", "editors"] if get => Policy::Handler,
        ["api", "panes", id, "hook" | "upload" | "paste"] if !get => {
            pane(id).map_or(Policy::Owner, |p| Policy::On(p, Role::Editor))
        }
        // M35: a way into a studio box is the owner's (it signs in as them).
        ["api", "blocks", _, "call", "enter"] => Policy::Owner,
        // M36: a forge block's login, and fetching its code into the
        // owner's clone and opening panes there, are the owner's. Writes
        // (comment, review, merge) are the owner's and editors'.
        // M37: an agent on an issue works in the owner's clone, as them.
        // M40: a webhook on the repository (*Live updates*) is the owner's.
        ["api", "blocks", _, "call", "login" | "diff" | "checkout" | "agent" | "live"] => Policy::Owner,
        // M77: the agents block's *Run here*, a recipe on the owner's host
        // with their secrets, is the owner's.
        ["api", "blocks", _, "call", "run_here"] => Policy::Owner,
        // M77: what this machine offers its team, and which project's
        // recipes the agents block lists, are the owner's.
        ["api", "blocks", _, "call", "offer" | "unoffer" | "recipes"] => Policy::Owner,
        // So is *Run there*: an agent on another of the owner's machines.
        ["api", "blocks", _, "call", "run_there"] => Policy::Owner,
        // #302: who chant records a workspace's gates as approved by is
        // the owner's to say. #620: so is starting behold on the owner's
        // host for a workspace's graph.
        ["api", "blocks", _, "call", "principals" | "graph"] => Policy::Owner,
        // #618: where a workspace's proposed decisions link to.
        ["api", "blocks", _, "call", "hud"] => Policy::Owner,
        // #963: a Doc is written by the agent that builds it and the owner's
        // CLI; an editor's browser could otherwise rewrite the owner's
        // report. #965: so are its pictures.
        [
            "api",
            "blocks",
            _,
            "call",
            "doc_outline" | "doc_fill" | "doc_add_section" | "doc_rename" | "doc_asset_put" | "doc_share_ask",
        ] => Policy::Owner,
        // #1066: a Doc's link is the owner's, and the handler refuses an
        // agent on the owner's CLI too: sharing publishes, and reading the
        // link back reads its key.
        ["api", "blocks", _, "call", "doc_share" | "doc_share_update" | "doc_unshare" | "doc_shares"] => Policy::Owner,
        // M203: a project's own issue, as this machine read it for its
        // owner, is the owner's: whoever else sees the block reads it as
        // themselves on the platform, or not at all.
        ["api", "blocks", _, "call", "native_issue"] => Policy::Owner,
        // #965: reading a picture is a call (a POST), and a viewer's page
        // shows the Doc's pictures: without this row the default below
        // would ask for an editor.
        ["api", "blocks", id, "call", "doc_asset"] if !get => {
            pane(id).map_or(Policy::Owner, |p| Policy::On(p, Role::Viewer))
        }
        // Arugula #85: so are an agent (or chat) block's kept images (M71),
        // which its transcript names and a viewer's page shows. Reading one
        // changes nothing.
        ["api", "blocks", id, "call", "image"] if !get => {
            pane(id).map_or(Policy::Owner, |p| Policy::On(p, Role::Viewer))
        }
        ["api", "blocks", id, "call", _] if !get => pane(id).map_or(Policy::Owner, |p| Policy::On(p, Role::Editor)),
        // M76: what's offered to other people's agents is the owner's to
        // choose; the cards (and, from M78, their tasks) are for anyone who
        // reaches this machine.
        ["api", "a2a", "offers" | "recipes" | "catalog" | "waiting" | "grants" | "delegate" | "run"] => Policy::Owner,
        // The Agents page's recipes: listing and writing them is the owner's
        // (writing, this machine's own account's: the handler checks).
        ["api", "a2a", "recipes", ..] => Policy::Owner,
        // M79: the handler checks the account too (a team's other owner is
        // `Owner` here, and may not answer).
        ["api", "a2a", "tasks", _, "consent"] => Policy::Owner,
        ["api", "a2a", "agents", ..] => Policy::Handler,
        // aru-143: a ladder start from another of this account's machines.
        // The handler checks its start ticket: of this account, from the
        // machine whose channel sends it.
        ["api", "a2a", "start"] if !get => Policy::Handler,
        // Arugula #1438: its stop. The handler closes only a block a ladder
        // start opened, for this account's machine that started it or the
        // board's lead.
        ["api", "a2a", "stop"] if !get => Policy::Handler,
        // M112: the handlers keep to the panes each person may read (and
        // from where a "from now" share starts).
        ["api", "history" | "events"] if get => Policy::Handler,
        // M24: the handler shows each person what they may read, and checks
        // each pane acted on.
        ["api", "attention"] if get => Policy::Handler,
        ["api", "attention", "act"] if !get => Policy::Handler,
        // An editor's agent (M14): the handler puts it on a VM of theirs.
        ["api", "blocks"] if !get => Policy::Handler,
        _ => Policy::Owner,
    }
}

/// The path's last segment, decoded (`segments`).
fn last(path: &str) -> Option<String> {
    segments(path).and_then(|mut s| s.pop())
}

fn refuse(status: StatusCode, why: &str) -> Response {
    (status, Json(json!({ "error": why }))).into_response()
}

pub async fn check(State(app): State<Arc<App>>, req: Request, next: Next) -> Response {
    let who = req.extensions().get::<Principal>().cloned().unwrap_or(Principal::Owner);
    if who.is_owner() {
        return next.run(req).await;
    }
    match policy(req.method(), req.uri().path()) {
        Policy::Anyone | Policy::Handler => next.run(req).await,
        Policy::Owner => refuse(StatusCode::FORBIDDEN, "only the owner can do that"),
        Policy::On(pane, need) => match app.mux.api(|r| Api::RoleOn(who.clone(), pane, r)).await.flatten() {
            Some((r, floor)) if r >= need => {
                if let Some(f) = floor
                    && let Err(why) = from_now(req.uri().path(), req.uri().query().unwrap_or(""), f)
                {
                    return refuse(StatusCode::FORBIDDEN, why);
                }
                // Typing into a pane on the owner's machine needs their trust
                // (M14).
                if crate::ops::drives(req.method(), req.uri().path()) {
                    let who = req.extensions().get::<Principal>().cloned().unwrap_or(Principal::Owner);
                    if let Some(Err(why)) = app.mux.api(|r| Api::MayDrive(who, pane, r)).await {
                        return refuse(StatusCode::FORBIDDEN, &why);
                    }
                }
                next.run(req).await
            }
            Some(_) => {
                let input_off = app.acl.input_off_holds(&who);
                let why =
                    arugula_proto::sharing::watching("you're watching this session; you can't change it", input_off);
                refuse(StatusCode::FORBIDDEN, &why)
            }
            None => refuse(StatusCode::NOT_FOUND, "no such pane"),
        },
    }
}

/// A "from now" share (M13): nothing before `floor` by any route. The
/// screen, live output, and tails from at or after it.
fn from_now(path: &str, query: &str, floor: u64) -> Result<(), &'static str> {
    let param = |k: &str| url_param(query, k);
    let last = last(path).unwrap_or_default();
    if last == "export.cast" {
        return Err("shared from now on: no history to export");
    }
    if last == "capture" && param("scope").is_some_and(|s| s != "screen") {
        return Err("shared from now on: the screen only");
    }
    if last == "tail" && !param("from").and_then(|f| f.parse::<u64>().ok()).is_some_and(|f| f >= floor) {
        return Err("shared from now on: tail with from at or after where the share began");
    }
    Ok(())
}

/// A query parameter, decoded as the handler's `Query` decodes it: else
/// `%73cope=scrollback` would be no scope here and the scrollback there.
fn url_param(query: &str, key: &str) -> Option<String> {
    url::form_urlencoded::parse(query.as_bytes()).find(|(k, _)| k == key).map(|(_, v)| v.into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ops::drives;

    /// The owner's settings routes (#575): what each needs, written out. The
    /// push and notify routes and a mention are the handler's to check; the
    /// push key is anyone's; the rest are the owner's.
    #[test]
    fn the_settings_routes_keep_their_policies() {
        let (g, p, u) = (Method::GET, Method::POST, Method::PUT);
        for (m, path, want) in [
            (&g, "/api/ide", Policy::Owner),
            (&u, "/api/ide", Policy::Owner),
            (&p, "/api/ide/mention", Policy::Handler),
            (&g, "/api/agents/adapters", Policy::Owner),
            (&p, "/api/agents/adapters/claude/install", Policy::Owner),
            (&g, "/api/conversations", Policy::Owner),
            (&p, "/api/conversations/open", Policy::Owner),
            (&p, "/api/conversations/continue", Policy::Owner),
            (&g, "/api/machines", Policy::Owner),
            (&p, "/api/machines/4/reset", Policy::Owner),
            (&g, "/api/push/key", Policy::Anyone),
            (&p, "/api/push/subscribe", Policy::Handler),
            (&p, "/api/push/test", Policy::Handler),
            (&g, "/api/notify", Policy::Handler),
            (&p, "/api/notify", Policy::Handler),
            (&g, "/api/hosts/self/agents", Policy::Owner),
            (&p, "/api/hosts/self/agents/refresh", Policy::Owner),
        ] {
            assert_eq!(policy(m, path), want, "{m} {path}");
        }
    }

    /// The files, host-list and setup routes (#578): what each needs, written
    /// out. `cd` is an editor's on the pane; `GET /api/host` is anyone's; the
    /// rest, and every other method on these paths, are the owner's.
    #[test]
    fn the_files_hosts_and_setup_routes_keep_their_policies() {
        let (g, p, d, u) = (Method::GET, Method::POST, Method::DELETE, Method::PUT);
        for (m, path, want) in [
            (&g, "/api/fs/list", Policy::Owner),
            (&g, "/api/fs/stat", Policy::Owner),
            (&g, "/api/fs/read", Policy::Owner),
            (&g, "/api/fs/watch", Policy::Owner),
            (&g, "/api/fs/recent", Policy::Owner),
            (&p, "/api/panes/3/cd", Policy::On(3, Role::Editor)),
            (&p, "/api/panes/x/cd", Policy::Owner),
            (&g, "/api/panes/3/cd", Policy::Owner),
            (&g, "/api/host", Policy::Anyone),
            (&p, "/api/host", Policy::Owner),
            (&g, "/api/hosts", Policy::Owner),
            (&p, "/api/hosts", Policy::Owner),
            (&d, "/api/hosts/box", Policy::Owner),
            // A host named like a pane is still a host.
            (&d, "/api/hosts/3", Policy::Owner),
            (&g, "/api/setup", Policy::Owner),
            (&p, "/api/setup/tailscale", Policy::Owner),
            (&p, "/api/setup/control", Policy::Owner),
            (&p, "/api/setup/claude", Policy::Owner),
            (&p, "/api/setup/hooks", Policy::Owner),
            (&p, "/api/setup/agents/claude", Policy::Owner),
            // Arugula #2203: Sign in with Claude answers a subscription's token.
            (&p, "/api/hosted/claude-login", Policy::Owner),
            (&Method::DELETE, "/api/hosted/claude-login", Policy::Owner),
            (&p, "/api/hosted/claude-login/code", Policy::Owner),
        ] {
            assert_eq!(policy(m, path), want, "{m} {path}");
        }
        // The other methods on a pane's `cd` never were the editor's route.
        assert_eq!(policy(&u, "/api/hosts/box"), Policy::Owner);
    }

    /// The access routes (#578): sharing, ssh invites, who may do what, an
    /// invite, the team pins, MCP tokens, and the sign-in link. Every one is
    /// the owner's, as they were when `authz` had no arm for them; an editor
    /// or a viewer is refused whatever the method.
    #[test]
    fn the_access_routes_are_the_owners() {
        let (g, p, d) = (Method::GET, Method::POST, Method::DELETE);
        for (m, path) in [
            (&g, "/api/shares"),
            (&p, "/api/shares"),
            (&d, "/api/shares/3"),
            (&g, "/api/guests"),
            (&p, "/api/guests"),
            (&d, "/api/guests/3"),
            (&g, "/api/acl"),
            (&p, "/api/acl"),
            // Arugula #681: the access view, on every path (socket, tailnet,
            // control alike: the policy is the same table).
            (&g, "/api/access"),
            (&p, "/api/access"),
            (&p, "/api/links"),
            (&g, "/api/links"),
            (&d, "/api/links/0123456789ab"),
            (&p, "/api/invite"),
            (&g, "/api/team-pins"),
            (&p, "/api/team-pins"),
            (&g, "/api/mcp/tokens"),
            (&p, "/api/mcp/tokens"),
            (&d, "/api/mcp/tokens/laptop"),
            (&g, "/api/signin-link"),
        ] {
            assert_eq!(policy(m, path), Policy::Owner, "{m} {path}");
        }
    }

    #[test]
    fn policies() {
        let g = Method::GET;
        let p = Method::POST;
        assert_eq!(policy(&g, "/api/host"), Policy::Anyone);
        assert_eq!(policy(&g, "/api/panes/3/capture"), Policy::On(3, Role::Viewer));
        assert_eq!(policy(&p, "/api/panes/3/send"), Policy::On(3, Role::Editor));
        assert_eq!(policy(&p, "/api/panes/3/close"), Policy::On(3, Role::Editor));
        for path in ["/api/panes/3/upload", "/api/panes/3/paste"] {
            assert_eq!(policy(&p, path), Policy::On(3, Role::Editor), "{path}");
            assert!(drives(&p, path), "{path}");
        }
        assert!(!drives(&p, "/api/panes/3/capture"));
        assert!(!drives(&g, "/api/panes/3/capture"));
        assert_eq!(policy(&p, "/api/blocks/7/call/approve"), Policy::On(7, Role::Editor));
        assert_eq!(policy(&p, "/api/blocks/7/call/expire"), Policy::On(7, Role::Editor));
        assert_eq!(policy(&p, "/api/panes/3/capture"), Policy::Owner);
        assert_eq!(policy(&g, "/api/panes"), Policy::Owner);
        assert_eq!(policy(&p, "/api/run"), Policy::Owner);
        assert_eq!(policy(&g, "/api/fs/read"), Policy::Owner);
        assert_eq!(policy(&g, "/api/search"), Policy::Owner);
        // M112: history and events keep to what each person may read.
        assert_eq!(policy(&g, "/api/history"), Policy::Handler);
        assert_eq!(policy(&g, "/api/events"), Policy::Handler);
        assert_eq!(policy(&p, "/api/acl"), Policy::Owner);
        // #233: inviting, and the owner's browser's team pins.
        assert_eq!(policy(&p, "/api/invite"), Policy::Owner);
        assert_eq!(policy(&p, "/api/team-pins"), Policy::Owner);
        assert_eq!(policy(&g, "/api/team-pins"), Policy::Owner);
        assert_eq!(policy(&g, "/api/panes/x/capture"), Policy::Owner);
        assert_eq!(policy(&g, "/api/panes/3/diff"), Policy::On(3, Role::Viewer));
        assert_eq!(policy(&g, "/api/ide"), Policy::Owner);
        assert_eq!(policy(&Method::PUT, "/api/ide"), Policy::Owner);
        assert_eq!(policy(&g, "/api/rules"), Policy::Owner);
        assert_eq!(policy(&Method::DELETE, "/api/rules/0"), Policy::Owner);
        assert_eq!(policy(&g, "/api/editors/vsix"), Policy::Owner);
        assert_eq!(policy(&g, "/api/hosts/self/shell-env"), Policy::Owner);
        assert_eq!(policy(&p, "/api/hosts/self/shell-env/refresh"), Policy::Owner);
        assert_eq!(policy(&p, "/api/blocks/7/call/enter"), Policy::Owner);
        assert_eq!(policy(&p, "/api/blocks/7/call/checkout"), Policy::Owner);
        assert_eq!(policy(&p, "/api/blocks/7/call/live"), Policy::Owner);
        assert_eq!(policy(&p, "/api/blocks/7/call/agent"), Policy::Owner);
        assert_eq!(policy(&p, "/api/blocks/7/call/run_here"), Policy::Owner);
        assert_eq!(policy(&p, "/api/blocks/7/call/principals"), Policy::Owner);
        assert_eq!(policy(&p, "/api/blocks/7/call/hud"), Policy::Owner);
        assert_eq!(policy(&p, "/api/blocks/7/call/native_issue"), Policy::Owner);
        assert_eq!(policy(&p, "/api/blocks/7/call/why"), Policy::On(7, Role::Editor));
        assert_eq!(policy(&p, "/api/blocks/7/call/graph"), Policy::Owner);
        // #963: a Doc is written by its owner only, and read by a viewer.
        // #1066: ...and so is a Doc's link, whose methods publish it, take
        // it down and read its key back.
        for method in ["doc_share", "doc_share_update", "doc_unshare", "doc_shares"] {
            assert_eq!(policy(&p, &format!("/api/blocks/7/call/{method}")), Policy::Owner, "{method}");
        }
        // The account list's way in is the same: operations, so the rows are theirs.
        assert_eq!(policy(&g, "/api/doc-links/0123456789abcdef0123456789abcdef"), Policy::Owner);
        assert_eq!(policy(&Method::DELETE, "/api/doc-links/0123456789abcdef0123456789abcdef"), Policy::Owner);
        for method in ["doc_outline", "doc_fill", "doc_add_section", "doc_rename", "doc_asset_put", "doc_share_ask"] {
            assert_eq!(policy(&p, &format!("/api/blocks/7/call/{method}")), Policy::Owner, "{method}");
        }
        // #965: ...but its pictures are read by a viewer, whose page shows
        // them. The row is for the Doc's method alone: another block's
        // `asset` is the editor's.
        assert_eq!(policy(&p, "/api/blocks/7/call/doc_asset"), Policy::On(7, Role::Viewer));
        assert_eq!(policy(&p, "/api/blocks/7/call/asset"), Policy::On(7, Role::Editor));
        // Arugula #85: an agent block's kept images are read by a viewer too.
        assert_eq!(policy(&p, "/api/blocks/7/call/image"), Policy::On(7, Role::Viewer));
        assert_eq!(policy(&p, "/api/blocks/7/call/images"), Policy::On(7, Role::Editor));
        assert_eq!(policy(&g, "/api/blocks/7"), Policy::On(7, Role::Viewer));
        assert_eq!(policy(&p, "/api/blocks/7/call/comment"), Policy::On(7, Role::Editor));
        assert_eq!(policy(&p, "/api/blocks/7/call/answer"), Policy::On(7, Role::Editor));
        assert_eq!(policy(&p, "/api/studio"), Policy::Owner);
        assert_eq!(policy(&g, "/api/studio/apps"), Policy::Owner);
    }

    /// #578 part c: sandboxes and studio were the owner's by the default
    /// arm; as operations they say so, and an editor, a viewer or a guest is
    /// refused all of them (studio's login is a way into a box as the
    /// owner).
    #[test]
    fn sandboxes_and_studio_stay_the_owners() {
        let (g, p, u, d) = (Method::GET, Method::POST, Method::PUT, Method::DELETE);
        for (m, path) in [
            // A name that is a number is still not a pane.
            (&u, "/api/studio/followers/7"),
            (&g, "/api/sandboxes"),
            (&g, "/api/studio"),
            (&p, "/api/studio"),
            (&d, "/api/studio"),
            (&g, "/api/studio/apps"),
            (&u, "/api/studio/followers/pinboard"),
            (&d, "/api/studio/followers/pinboard"),
        ] {
            assert_eq!(policy(m, path), Policy::Owner, "{m} {path}");
        }
    }

    /// The router hands handlers decoded path segments, so the policy is
    /// decided on them too: an encoded name is the same call.
    #[test]
    fn encoded_paths() {
        let p = Method::POST;
        for m in ["%70rincipals", "%65nter", "agen%74", "run%5Fhere", "%6C%6F%67%69%6E", "%68ud", "gr%61ph"] {
            assert_eq!(policy(&p, &format!("/api/blocks/7/call/{m}")), Policy::Owner, "{m}");
        }
        assert_eq!(policy(&p, "/api/blocks/7/call/%61pprove"), Policy::On(7, Role::Editor));
        assert_eq!(policy(&p, "/api/blocks/%37/call/approve"), Policy::On(7, Role::Editor));
        // Not UTF-8 once decoded: the router refuses it, and so do we.
        assert_eq!(policy(&p, "/api/blocks/7/call/%FF"), Policy::Owner);
        assert!(drives(&p, "/api/panes/3/%73end"));
    }

    /// What drives a pane is declared (`Op::DRIVES`) or listed
    /// (`DRIVES_HAND_WRITTEN`), not guessed from a path's last segment (#574).
    #[test]
    fn what_drives_a_pane_is_declared() {
        let (g, p) = (Method::GET, Method::POST);
        for verb in ["send", "keys", "mouse", "followup", "upload", "paste"] {
            assert!(drives(&p, &format!("/api/panes/3/{verb}")), "{verb}");
            assert!(drives(&p, &format!("/api/blocks/3/call/{verb}")), "block call {verb}");
            // Only a POST types.
            assert!(!drives(&g, &format!("/api/panes/3/{verb}")), "GET {verb}");
        }
        // #959: prompting an agent, and `cd`, type too.
        for verb in ["prompt", "cd"] {
            assert!(drives(&p, &format!("/api/panes/3/{verb}")), "{verb}");
        }
        // So do the calls an agent's hooks make: they speak for the pane.
        for verb in ["attention", "ask", "ask/withdraw", "permit", "hook", "inbox"] {
            assert!(drives(&p, &format!("/api/panes/3/{verb}")), "{verb}");
        }
        // An editor's other calls on a pane don't.
        for verb in ["close", "capture", "diff", "process"] {
            assert!(!drives(&p, &format!("/api/panes/3/{verb}")), "{verb}");
        }
        // Answering for an agent is checked by its handler (`api::call`),
        // which tells an agent's prompt from a gate's review.
        assert!(!drives(&p, "/api/blocks/3/call/approve"));
        // A route that is no operation and ends in one of the names doesn't.
        assert!(!drives(&p, "/api/foo/send"));
        assert!(!drives(&p, "/api/panes/3/send/extra"));
        assert!(!drives(&p, "/api/panes/3/%ff"));
    }

    /// An operation (`ops::policy`) is decided on the decoded path too: an
    /// editor-only principal's pane 1 is `%31` as well.
    #[test]
    fn an_operations_encoded_path_is_its_plain_paths_policy() {
        let p = Method::POST;
        for path in ["/api/panes/1/close", "/api/panes/%31/close", "/api/panes/1/%63lose"] {
            assert_eq!(policy(&p, path), Policy::On(1, Role::Editor), "{path}");
        }
        for path in ["/api/hosts/self/shell-env/refresh", "/api/%68osts/self/shell-env/%72efresh"] {
            assert_eq!(policy(&p, path), Policy::Owner, "{path}");
        }
        assert_eq!(policy(&Method::GET, "/api/%70anes"), Policy::Owner);
        assert_eq!(policy(&p, "/api/panes/%FF/close"), Policy::Owner);
    }

    #[test]
    fn from_now_shares() {
        assert!(from_now("/api/panes/3/capture", "", 100).is_ok());
        assert!(from_now("/api/panes/3/capture", "scope=screen&format=ansi", 100).is_ok());
        assert!(from_now("/api/panes/3/capture", "scope=scrollback", 100).is_err());
        assert!(from_now("/api/panes/3/tail", "", 100).is_err());
        assert!(from_now("/api/panes/3/tail", "from=99", 100).is_err());
        assert!(from_now("/api/panes/3/tail", "from=100&follow=1", 100).is_ok());
        assert!(from_now("/api/panes/3/export.cast", "", 100).is_err());
        assert!(from_now("/api/panes/3/process", "", 100).is_ok());
        // The handler's query is decoded: so is ours.
        assert!(from_now("/api/panes/3/capture", "%73cope=scrollback", 100).is_err());
        assert!(from_now("/api/panes/3/capture", "scope=%73creen", 100).is_ok());
        assert!(from_now("/api/panes/3/tail", "%66rom=100", 100).is_ok());
        assert!(from_now("/api/panes/3/%74ail", "", 100).is_err());
    }
}
