//! Operations (#451, #572): the daemon's half of each declaration in
//! `arugula_proto::op`. An operation is handled once ([`Handle`]); its HTTP
//! route ([`OpRoutes::op`]), its line in the access check ([`policy`]) and,
//! where it has one, its MCP tool or kind (`mcp/ops.rs`) come from that.
//!
//! The handler runs the same for every surface. Where the surfaces differ on
//! purpose, it asks [`Cx`]: who is calling and by which way in (an access
//! check an MCP agent's token needs and HTTP's middleware already made), and
//! its errors ([`OpError`]) are worded by each surface as before. The design
//! is in `docs/operations.md`.

pub(crate) mod access;
mod acl;
mod calls;
pub(crate) mod close;
mod feedback;
mod flags;
mod fs;
mod hosts;
pub mod input;
mod inspect;
mod notify;
mod nvim;
mod panes;
pub mod prompt;
mod rules;
mod settings;
mod setup;
mod shares;
mod sharing;
mod shell_env;
mod signin;
mod telemetry;
mod tokens;
mod wait;
pub(crate) mod waits;

use std::sync::Arc;

use arugula_core::Role;
use arugula_proto::{
    PaneId, every_op,
    op::{Access, Method, Op, Request},
};
use axum::{
    Json, Router,
    extract::{FromRequest, FromRequestParts, Path, Query, State},
    http::{StatusCode, request::Parts},
    response::{IntoResponse, Response},
    routing::{MethodRouter, delete, get, post, put},
};

use crate::{acl::Principal, api::ApiError, mcp::tools::Call, server::App};

/// Why an operation didn't happen. Each surface words it: HTTP as a status
/// and the sentence it always sent, MCP as a sentence an agent can act on.
#[derive(Debug)]
pub enum OpError {
    /// No such pane: HTTP's 404 "no pane %N"; MCP says what became of it.
    NoPane(PaneId),
    /// Not this caller's to do (403).
    Forbidden(String),
    /// No such flag (404), with the sentence that names the ones there are.
    NoFlag(String),
    /// The state dir couldn't be written (500).
    Failed(String),
    /// What an MCP agent's token doesn't reach. HTTP's middleware checks
    /// before a handler runs, so it never sees one.
    Unreachable(String),
    /// Any other refusal, with the status and sentence its handler had before
    /// it was an operation (a pane that closed while waited on, 410).
    Status(StatusCode, String),
    /// A refusal whose body is plain text, not `{"error": …}`, as its
    /// handler sent it before it was an operation (HTTP only: the other
    /// surfaces word it as `Status`).
    Text(StatusCode, String),
}

impl From<ApiError> for OpError {
    fn from(ApiError(code, why): ApiError) -> Self {
        OpError::Status(code, why)
    }
}

impl OpError {
    /// The sentence an MCP agent gets for it (a pane that's gone aside).
    pub fn sentence(self) -> String {
        match self {
            OpError::NoPane(id) => format!("no pane %{id}"),
            OpError::Forbidden(why)
            | OpError::Unreachable(why)
            | OpError::NoFlag(why)
            | OpError::Failed(why)
            | OpError::Status(_, why)
            | OpError::Text(_, why) => why,
        }
    }

    pub fn http(self) -> ApiError {
        match self {
            OpError::NoPane(id) => ApiError(StatusCode::NOT_FOUND, format!("no pane %{id}")),
            OpError::Forbidden(why) | OpError::Unreachable(why) => ApiError(StatusCode::FORBIDDEN, why),
            OpError::NoFlag(why) => ApiError(StatusCode::NOT_FOUND, why),
            OpError::Failed(why) => ApiError(StatusCode::INTERNAL_SERVER_ERROR, why),
            OpError::Status(code, why) | OpError::Text(code, why) => ApiError(code, why),
        }
    }
}

/// Which way a call came in.
pub enum Via<'a> {
    /// An HTTP request, past `authz::check`: who asks (and whether that's
    /// the owner), and whether the owner's CLI says an agent runs it.
    /// `acting`: a team's other owner (#935), who is `Owner` here but not
    /// this machine's own account (the Doc links' gate, #1066). `caller`:
    /// the device, through control.
    Http {
        who: Principal,
        owner: bool,
        agent: bool,
        acting: Option<Principal>,
        caller: Option<Box<crate::e2e::Caller>>,
        /// It came over the tailnet (`access::ViaTailnet`).
        tailnet: bool,
    },
    /// An MCP tool call, with its caller's scope.
    Mcp(&'a Call<'a>),
}

/// What a handler knows about the call.
pub struct Cx<'a> {
    pub app: &'a Arc<App>,
    pub via: Via<'a>,
}

impl Cx<'_> {
    /// What `access` means for this caller on `pane`, where the way in
    /// hasn't checked it: an MCP agent block's token reads its own tab and
    /// drives what it started. Over HTTP, `authz::check` already did.
    pub async fn may(&self, access: Access, pane: PaneId) -> Result<(), OpError> {
        let Via::Mcp(call) = &self.via else { return Ok(()) };
        let r = match access {
            Access::Pane(Role::Viewer) => call.readable(pane).await.map(|_| ()),
            Access::Pane(_) => call.drivable(pane).await.map(|_| ()),
            Access::Owner | Access::Handler | Access::Anyone => Ok(()),
        };
        r.map_err(OpError::Unreachable)
    }

    /// Who asks, for what is recorded as theirs or shown by what they may
    /// see. Only HTTP knows: an MCP caller is an agent's token, not a person.
    pub fn principal(&self) -> Result<Principal, OpError> {
        match &self.via {
            Via::Http { who, .. } => Ok(who.clone()),
            Via::Mcp(_) => Err(OpError::Unreachable("that is for a person, not an agent's token".into())),
        }
    }

    /// Who asks, as what they did is recorded: `api::who_is`.
    pub async fn driver(&self) -> Result<Option<arugula_proto::Driver>, OpError> {
        let who = self.principal()?;
        let caller = match &self.via {
            Via::Http { caller, .. } => caller.as_deref(),
            Via::Mcp(_) => None,
        };
        Ok(crate::api::who_is(self.app, who, caller).await)
    }

    /// A team's other owner (#935): `Owner` here, but not this machine's own
    /// account, which is what the Doc links' keys belong to (#1066).
    pub fn co_owner(&self) -> bool {
        matches!(self.via, Via::Http { acting: Some(_), .. })
    }

    /// The owner at this machine: on its socket, or its own page on
    /// loopback. Not through control, not over the tailnet, not an agent:
    /// what only the machine may set (remote input, Arugula #1194) asks.
    pub fn at_the_machine(&self) -> bool {
        matches!(self.via, Via::Http { owner: true, agent: false, tailnet: false, caller: None, .. })
    }

    /// An agent, or someone who isn't the owner: what the owner keeps for
    /// themselves (an invite block, #234) refuses them. Every MCP caller is
    /// an agent.
    pub fn agent_or_guest(&self) -> bool {
        match self.via {
            Via::Http { owner, agent, .. } => !owner || agent,
            Via::Mcp(_) => true,
        }
    }
}

/// The daemon's half of an operation: what it does, once for every way in.
///
/// `M` says whose it is (#232): `()` for the base's own, or a marker type
/// of the feature crate that handles it. The operation types are
/// `arugula-proto`'s, so only the crate that defines `Handle` may write
/// `impl Handle for SomeOp`; another crate writes `impl Handle<Mine> for
/// SomeOp` with a type of its own as `M`, and routes it with
/// [`OpRoutes::op_of`].
pub trait Handle<M = ()>: Op {
    fn handle(cx: &Cx<'_>, path: Self::Path, req: Self::Req)
    -> impl Future<Output = Result<Self::Res, OpError>> + Send;
}

/// A route's path segment, as axum extracts it: nothing, a pane (with
/// axum's own answer to one that isn't a number, as before) or a name.
pub trait FromPath: Sized {
    fn from_parts(parts: &mut Parts) -> impl Future<Output = Result<Self, Response>> + Send;
}

impl FromPath for () {
    async fn from_parts(_: &mut Parts) -> Result<Self, Response> {
        Ok(())
    }
}

/// A pane, or a session (the same `u32`).
impl FromPath for PaneId {
    async fn from_parts(parts: &mut Parts) -> Result<Self, Response> {
        Path::<PaneId>::from_request_parts(parts, &()).await.map(|Path(id)| id).map_err(IntoResponse::into_response)
    }
}

impl FromPath for usize {
    async fn from_parts(parts: &mut Parts) -> Result<Self, Response> {
        Path::<usize>::from_request_parts(parts, &()).await.map(|Path(i)| i).map_err(IntoResponse::into_response)
    }
}

impl FromPath for String {
    async fn from_parts(parts: &mut Parts) -> Result<Self, Response> {
        Path::<String>::from_request_parts(parts, &()).await.map(|Path(s)| s).map_err(IntoResponse::into_response)
    }
}

impl FromPath for (String, String) {
    async fn from_parts(parts: &mut Parts) -> Result<Self, Response> {
        Path::<(String, String)>::from_request_parts(parts, &())
            .await
            .map(|Path(p)| p)
            .map_err(IntoResponse::into_response)
    }
}

/// Whether `O`'s feature is on here (#347): an operation that names a flag
/// (`Op::FLAG`) is refused, by every way in, where the machine has it off,
/// as a route that isn't there (404) that says how to turn it on.
pub fn flagged<O: Op>(app: &App) -> Result<(), OpError> {
    match O::FLAG {
        Some(flag) => crate::lab_flags::flag(app.control.state_dir(), flag)
            .map_err(|why| OpError::Status(StatusCode::NOT_FOUND, why)),
        None => Ok(()),
    }
}

/// An operation's HTTP handler: the path, the body (or none), who asks, the
/// owner's check for an owner's operation (`authz::check` makes it first;
/// this is the handler's own, as `owner_only` was), then the handler.
async fn serve<O, M>(State(app): State<Arc<App>>, req: axum::extract::Request) -> Response
where
    O: Handle<M>,
    O::Path: FromPath,
{
    if let Err(e) = flagged::<O>(&app) {
        return e.http().into_response();
    }
    let (mut parts, body) = req.into_parts();
    let path = match O::Path::from_parts(&mut parts).await {
        Ok(p) => p,
        Err(r) => return r,
    };
    let who = parts.extensions.get::<Principal>().cloned().unwrap_or(Principal::Owner);
    let owner = who.is_owner();
    let agent = crate::invite::agent(&parts.headers);
    let caller = parts.extensions.get::<crate::e2e::Caller>().cloned().map(Box::new);
    let acting = caller.as_ref().filter(|_| owner).and_then(|c| app.control.co_owner_of(&c.account));
    let tailnet = parts.extensions.get::<crate::access::ViaTailnet>().is_some();
    let body = match <O::Req as Request>::without_body() {
        Some(none) => none,
        // A GET's request is its query string.
        None if O::METHOD == Method::Get => match Query::<O::Req>::try_from_uri(&parts.uri) {
            Ok(Query(q)) => q,
            Err(r) => return r.into_response(),
        },
        None => {
            let req = axum::extract::Request::from_parts(parts, body);
            match <O::Req as Request>::absent() {
                // A body that may be left off (`Content-Type` and all).
                Some(none) => match Option::<Json<O::Req>>::from_request(req, &()).await {
                    Ok(b) => b.map_or(none, |Json(b)| b),
                    Err(r) => return r.into_response(),
                },
                None => match Json::<O::Req>::from_request(req, &()).await {
                    Ok(Json(b)) => b,
                    Err(r) => return r.into_response(),
                },
            }
        }
    };
    if O::ACCESS == Access::Owner && !owner {
        return ApiError(StatusCode::FORBIDDEN, "only the owner can".into()).into_response();
    }
    let cx = Cx { app: &app, via: Via::Http { who, owner, agent, acting, caller, tailnet } };
    match <O as Handle<M>>::handle(&cx, path, body).await {
        Ok(res) => Json(res).into_response(),
        Err(OpError::Text(code, why)) => (code, why).into_response(),
        Err(e) => e.http().into_response(),
    }
}

/// Routes for operations, beside the hand-written ones.
pub trait OpRoutes: Sized {
    /// `O`'s route, at its path and method: one of the base's own.
    fn op<O>(self) -> Self
    where
        O: Handle,
        O::Path: FromPath,
    {
        self.op_of::<O, ()>()
    }

    /// `O`'s route, handled by `M`'s crate (`impl Handle<M> for O`).
    fn op_of<O, M>(self) -> Self
    where
        O: Handle<M>,
        O::Path: FromPath,
        M: 'static;
}

impl OpRoutes for Router<Arc<App>> {
    fn op_of<O, M>(self) -> Self
    where
        O: Handle<M>,
        O::Path: FromPath,
        M: 'static,
    {
        let m: MethodRouter<Arc<App>> = match O::METHOD {
            Method::Get => get(serve::<O, M>),
            Method::Post => post(serve::<O, M>),
            Method::Put => put(serve::<O, M>),
            Method::Delete => delete(serve::<O, M>),
        };
        self.route(O::PATH, m)
    }
}

/// Whether `parts` (a path's decoded segments) are the route `template`
/// (`{…}` matches any one segment), and the segment it matched, if any.
fn matches<'p>(template: &str, parts: &[&'p str]) -> Option<Option<&'p str>> {
    let t: Vec<&str> = template.trim_start_matches('/').split('/').collect();
    if t.len() != parts.len() {
        return None;
    }
    let mut hole = None;
    for (t, p) in t.iter().zip(parts) {
        if t.starts_with('{') && t.ends_with('}') {
            hole = Some(*p);
        } else if t != p {
            return None;
        }
    }
    Some(hole)
}

/// What an operation's route needs from someone who isn't the owner, for
/// `authz::check`: `None` for a route that isn't an operation. It matches
/// the path's segments decoded, as `authz::policy` does and the router does
/// for the ones it hands a handler, so `/api/panes/%31/close` is pane 1's.
/// A segment that isn't UTF-8 once decoded is `None` too, and `authz` gives
/// that the owner.
pub(crate) fn policy(method: &axum::http::Method, path: &str) -> Option<crate::authz::Policy> {
    use crate::authz::Policy;
    let parts = crate::authz::segments(path)?;
    let parts: Vec<&str> = parts.iter().map(String::as_str).collect();
    let mut found = None;
    macro_rules! look {
        ($o:ty) => {
            if found.is_none()
                && method.as_str() == <$o as Op>::METHOD.as_str()
                && let Some(hole) = matches(<$o as Op>::PATH, &parts)
            {
                let pane = || hole.and_then(|s| s.parse::<PaneId>().ok());
                found = Some(match <$o as Op>::ACCESS {
                    Access::Owner => Policy::Owner,
                    Access::Anyone => Policy::Anyone,
                    Access::Handler => Policy::Handler,
                    Access::Pane(role) => pane().map_or(Policy::Owner, |p| Policy::On(p, role)),
                });
            }
        };
    }
    every_op!(look);
    found
}

/// The routes that drive a pane and are not operations (`Op::DRIVES` is how
/// an operation says it does), as `POST` templates: `authz::check` asks the
/// mux whether an editor may drive the pane for these too (M14).
const DRIVES_HAND_WRITTEN: &[&str] = &[
    // An agent's hook event, as its hooks send it: speaks for the pane.
    "/api/panes/{id}/hook",
    // M70: writes a file where the pane runs.
    "/api/panes/{id}/upload",
    // Typing a path into the pane (with upload).
    "/api/panes/{id}/paste",
    // A block call is any method of any block: on a pane that isn't a block,
    // `send` and `keys` type into it (`api::call`), and `mouse`, `followup`,
    // `upload` and `paste` were driving by their name before DRIVES (#574).
    "/api/blocks/{id}/call/send",
    "/api/blocks/{id}/call/keys",
    "/api/blocks/{id}/call/mouse",
    "/api/blocks/{id}/call/followup",
    "/api/blocks/{id}/call/upload",
    "/api/blocks/{id}/call/paste",
];

/// Whether `method path` types into a pane, so needs the owner's trust on
/// their machine for an editor to call it (M14): an operation with `DRIVES`,
/// or a hand-written route on `DRIVES_HAND_WRITTEN`. Matched on the decoded
/// segments, as `policy` is. A route that merely ends in `send` isn't one.
pub fn drives(method: &axum::http::Method, path: &str) -> bool {
    let Some(parts) = crate::authz::segments(path) else { return false };
    let parts: Vec<&str> = parts.iter().map(String::as_str).collect();
    let mut found = false;
    macro_rules! look {
        ($o:ty) => {
            found |= <$o as Op>::DRIVES
                && method.as_str() == <$o as Op>::METHOD.as_str()
                && matches(<$o as Op>::PATH, &parts).is_some();
        };
    }
    every_op!(look);
    found || (method == axum::http::Method::POST && DRIVES_HAND_WRITTEN.iter().any(|t| matches(t, &parts).is_some()))
}

/// Whether a read-only MCP token may call `O`: only a GET reads, unless its
/// answer grants access (`Op::CREDENTIAL`).
pub const fn read_only<O: Op>() -> bool {
    matches!(O::METHOD, Method::Get) && !O::CREDENTIAL
}

/// The routers whose routes are checked: each file, and the start of the
/// function that builds its router. An operation is added on the router its
/// route was on, so it keeps that router's place in `server.rs` (which
/// ways in reach it) and its layers (#578).
#[cfg(test)]
const ROUTERS: &[(&str, &str)] = &[
    ("src/api.rs", "pub fn routes()"),
    // #578 part a: fs, hosts, setup.
    ("src/fs.rs", "pub fn routes()"),
    ("src/hosts.rs", "pub fn routes()"),
    ("src/setup.rs", "pub fn routes()"),
    // #578 part b: access and credentials.
    ("src/share.rs", "pub fn api_routes()"),
    // Nested in `mod api`: its function ends at its own indent.
    ("src/acl_api.rs", "pub fn routes()"),
    ("src/acl_api.rs", "pub fn link_routes()"),
    ("../arugulad-invite/src/lib.rs", "    fn routes(&self"),
    // The conversations' (M33), the agent block's.
    ("../arugulad-agent/src/lib.rs", "    fn routes(&self"),
    // A hosted box's setup (M183).
    ("../arugulad-hosted/src/lib.rs", "    fn routes(&self"),
    ("src/mcp/tokens.rs", "pub fn api_routes()"),
    // MCP's server's: the card *What your agent can do here*.
    ("../arugulad-mcp/src/lib.rs", "    fn routes(&self, r: Router"),
    ("../arugulad-labs/src/guest_ssh.rs", "pub fn routes()"),
    // The editor's: the IDE's operations here, and from its own crate the
    // extension's download and the socket's route editors join on.
    ("src/editors.rs", "pub fn routes("),
    ("../arugulad-editor/src/lib.rs", "    fn routes(&self"),
    ("../arugulad-editor/src/lib.rs", "    fn local_routes(&self"),
    // The Docs' (#1493, #1066).
    ("../arugulad-docs/src/lib.rs", "    fn routes(&self"),
    // The Unix socket's router: the only one with the sign-in link.
    ("src/server.rs", "pub fn local_router("),
    // #578 part c.
    ("../arugulad-labs/src/sandboxes.rs", "pub fn routes()"),
    ("../arugulad-labs/src/apps/routes.rs", "pub fn routes("),
];

/// The routes in [`ROUTERS`] that are not operations, each with why. A new
/// route is an operation unless it is here (`every_api_route_is_an_operation_or_hand_written`).
/// Entries leave as their operations arrive (#575–#578).
#[cfg(test)]
const HAND_WRITTEN: &[(&str, &str)] = &[
    // Streams, text and bytes: the answer isn't one JSON value.
    ("/api/events", "NDJSON stream"),
    ("/api/panes/{id}/tail", "follows as a stream"),
    ("/api/panes/{id}/capture", "plain text"),
    ("/api/panes/{id}/export.cast", "asciicast"),
    ("/api/editors/vsix", "binary download"),
    ("/api/hosted/setup/archive", "binary download: a tarball"),
    ("/api/panes/{id}/upload", "raw bytes, its own body limit (drives: DRIVES_HAND_WRITTEN)"),
    ("/api/panes/{id}/paste", "types a path into the pane (drives: DRIVES_HAND_WRITTEN)"),
    // A ladder start (aru-143): another machine's, let in by the start
    // ticket it carries, not by the caller's role.
    ("/api/a2a/start", "a machine's ladder start: its ticket decides"),
    ("/api/a2a/stop", "a machine's ladder stop: the block's start decides"),
    // Block calls: the arguments depend on the block's type and method (#459).
    ("/api/blocks/{id}/call/{method}", "block calls, decided per method"),
    ("/api/panes/{id}/hook", "hook input, not yet converted"),
    ("/api/panes/{id}/share-machine", "not yet converted, #575"),
    // Other path types and GET queries (#573).
    ("/api/history", "GET with a query"),
    ("/api/search", "GET with a query"),
    ("/api/sessions/{id}/secrets", "other path types, #573"),
    // Not asked for in #575's list; left.
    ("/api/editors", "settings, #575"),
    // Not yet converted for other reasons.
    ("/api/run", "composes several calls"),
    ("/api/attention", "not yet converted"),
    ("/api/attention/act", "not yet converted"),
    ("/api/blocks", "not yet converted"),
    ("/api/blocks/{id}", "not yet converted"),
    // #578 part a: fs, hosts, setup.
    ("/api/fs/read", "bytes, with the file's size in headers"),
    ("/api/fs/watch", "NDJSON stream"),
    // #578 part b: `local_router`'s own routes that stay as they are.
    ("/ws", "websocket"),
    ("/api/editors/connect", "websocket, editors join the swarm (M28)"),
    ("/api/daemon/stop", "stops the daemon, over the socket only"),
];

#[cfg(test)]
mod tests {
    use super::*;

    fn parts(path: &str) -> Vec<&str> {
        path.trim_start_matches('/').split('/').collect()
    }

    #[test]
    fn routes_match_their_templates() {
        assert_eq!(matches("/api/panes/{id}/close", &parts("/api/panes/3/close")), Some(Some("3")));
        assert_eq!(matches("/api/panes", &parts("/api/panes")), Some(None));
        assert_eq!(matches("/api/panes/{id}/close", &parts("/api/panes/3/send")), None);
        assert_eq!(matches("/api/panes", &parts("/api/panes/3")), None);
    }

    #[test]
    fn each_operation_is_its_own_policy() {
        use crate::authz::Policy;
        let (g, p) = (axum::http::Method::GET, axum::http::Method::POST);
        assert_eq!(policy(&p, "/api/panes/3/close"), Some(Policy::On(3, Role::Editor)));
        assert_eq!(policy(&p, "/api/panes/x/close"), Some(Policy::Owner));
        assert_eq!(policy(&g, "/api/panes/3/close"), None);
        assert_eq!(policy(&g, "/api/panes"), Some(Policy::Owner));
        assert_eq!(policy(&g, "/api/hosts/self/shell-env"), Some(Policy::Owner));
        assert_eq!(policy(&p, "/api/hosts/self/shell-env/refresh"), Some(Policy::Owner));
        assert_eq!(policy(&g, "/api/panes/3/capture"), None);
    }

    /// The policy is decided on what the router hands the handler (4a974df),
    /// not on the raw path: an encoded path is the plain one.
    #[test]
    fn an_encoded_path_has_its_plain_paths_policy() {
        use crate::authz::Policy;
        let p = axum::http::Method::POST;
        assert_eq!(policy(&p, "/api/panes/%33/close"), policy(&p, "/api/panes/3/close"));
        assert_eq!(policy(&p, "/api/panes/%33/close"), Some(Policy::On(3, Role::Editor)));
        // Owner operations, encoded in the literal segments.
        assert_eq!(policy(&p, "/api/hosts/self/shell-env/%72efresh"), Some(Policy::Owner));
        assert_eq!(policy(&axum::http::Method::GET, "/api/%70anes"), Some(Policy::Owner));
        // A segment that isn't UTF-8 once decoded isn't matched: authz gives the owner.
        assert_eq!(policy(&p, "/api/panes/%ff/close"), None);
    }

    /// One row per operation, from its declaration.
    fn rows() -> Vec<[String; 7]> {
        let mut rows = Vec::new();
        macro_rules! row {
            ($o:ty) => {
                rows.push([
                    <$o as Op>::NAME.to_owned(),
                    <$o as Op>::METHOD.as_str().to_owned(),
                    <$o as Op>::PATH.to_owned(),
                    format!("{:?}", <$o as Op>::ACCESS),
                    <$o as Op>::DRIVES.to_string(),
                    <$o as Op>::CREDENTIAL.to_string(),
                    read_only::<$o>().to_string(),
                ]);
            };
        }
        every_op!(row);
        rows.sort();
        rows
    }

    /// `ARUGULA_BLESS=1` rewrites `file` (under `tests/fixtures/`) after a
    /// change meant to alter it.
    fn against_fixture(file: &str, got: String) {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(file);
        if std::env::var_os("ARUGULA_BLESS").is_some() {
            std::fs::write(&path, &got).unwrap();
        }
        let want = std::fs::read_to_string(&path)
            .unwrap_or_else(|_| panic!("tests/fixtures/{file} (ARUGULA_BLESS=1 writes it)"));
        assert!(got == want, "{file} changed; ARUGULA_BLESS=1 rewrites {}", path.display());
    }

    /// Who may call what, in one reviewable place: every operation's
    /// `ACCESS`, `DRIVES` and `CREDENTIAL`.
    #[test]
    fn every_operations_access_is_this_table() {
        let mut got = String::from("# name method path access drives credential\n");
        for r in rows() {
            got += &format!("{} {} {} {} drives={} credential={}\n", r[0], r[1], r[2], r[3], r[4], r[5]);
        }
        against_fixture("ops-access.txt", got);
    }

    /// A read-only MCP token reaches a GET operation that isn't a
    /// `CREDENTIAL`, and nothing else. A new one shows up in review here.
    #[test]
    fn a_read_only_token_reaches_only_these_operations() {
        let mut got = String::from("# name method path\n");
        for r in rows().iter().filter(|r| r[6] == "true") {
            assert_eq!(r[1], "GET", "{} reads without being a GET", r[0]);
            assert_eq!(r[5], "false", "{} is a credential", r[0]);
            got += &format!("{} {} {}\n", r[0], r[1], r[2]);
        }
        against_fixture("ops-read-only.txt", got);
    }

    /// The paths [`ROUTERS`] add, and the operations they add with
    /// `.op::<…>()` (or a feature crate's `.op_of::<…, M>()`), read from the source (the router can't be walked once
    /// built). Routers not listed there are outside it.
    fn api_routes() -> (Vec<String>, Vec<String>) {
        let (mut paths, mut ops) = (Vec::new(), Vec::new());
        for (file, start) in ROUTERS {
            let src = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(file)).unwrap();
            let start = src.find(start).unwrap_or_else(|| panic!("{file} has no {start}"));
            // The function ends at a `}` at the indent it starts at.
            let line = &src[src[..start].rfind('\n').map_or(0, |i| i + 1)..];
            let end = format!("\n{}}}\n", &line[..line.len() - line.trim_start_matches(' ').len()]);
            let body = &src[start..start + src[start..].find(&end).unwrap()];
            for (i, _) in body.match_indices(".route(") {
                let rest = body[i + ".route(".len()..].trim_start();
                // A path is a string literal, or a `const NAME: &str = "…";` in the same file.
                let literal = match rest.strip_prefix('"') {
                    Some(lit) => lit,
                    None => {
                        let name = &rest[..rest.find(',').unwrap()];
                        let at = src.find(&format!("const {name}: &str = \"")).expect("a route's path is a string");
                        &src[at + format!("const {name}: &str = \"").len()..]
                    }
                };
                paths.push(literal[..literal.find('"').unwrap()].to_owned());
            }
            for (i, _) in body.match_indices(".op::<") {
                let rest = &body[i + ".op::<".len()..];
                ops.push(rest[..rest.find(">()").unwrap()].to_owned());
            }
            // A feature crate's: `.op_of::<SomeOp, Mine>()`.
            for (i, _) in body.match_indices(".op_of::<") {
                let rest = &body[i + ".op_of::<".len()..];
                ops.push(rest[..rest.find(',').unwrap()].trim().to_owned());
            }
        }
        (paths, ops)
    }

    #[test]
    fn every_api_route_is_an_operation_or_hand_written() {
        let (paths, declared) = api_routes();
        // Read something: routes still hand-written, and operations.
        assert!(!paths.is_empty() && declared.len() > 20, "read {} routes, {} operations", paths.len(), declared.len());
        let mut every = Vec::new();
        macro_rules! name {
            ($o:ty) => {
                every.push(stringify!($o).replace(' ', "").rsplit("::").next().unwrap().to_owned());
            };
        }
        every_op!(name);
        for o in &declared {
            assert!(every.contains(o), "a router routes {o}, which is not in every_op!");
        }
        for p in &paths {
            let hand = HAND_WRITTEN.iter().any(|(h, _)| h == p);
            assert!(
                hand,
                "{p} is a hand-written route not on HAND_WRITTEN: declare it as an operation, or list it with why"
            );
        }
        for (h, why) in HAND_WRITTEN {
            assert!(paths.iter().any(|p| p == h), "{h} ({why}) is on HAND_WRITTEN but no router in ROUTERS routes it");
        }
        for o in &every {
            assert!(declared.contains(o), "{o} is an operation no router in ROUTERS routes");
        }
    }
}
